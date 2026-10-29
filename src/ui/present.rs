//! Подписи для макета: тип и критичность инцидента, «Корпус N | A-6», «5 мин назад», ИИ-оценка.
//! Логика совпадает с мобильным приложением, чтобы подписи были одинаковыми.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::api::models::{Cell, Incident};

use super::widgets::Tone;

/// Название предприятия в подписях макета (приложение работает с одной птицефабрикой).
pub const FACTORY_NAME: &str = "Птицефабрика №1";

pub fn type_label(kind: Option<&str>) -> &'static str {
    match kind.unwrap_or("other") {
        "foreign_object" => "Посторонний предмет",
        "chicken_behavior" => "Ненормальное поведение цыплят",
        "drinker_issue" => "Проблема с поилкой",
        "lighting" => "Нарушение освещения",
        "room_damage" => "Повреждение помещения",
        "equipment_failure" => "Отказ оборудования",
        _ => "Другое",
    }
}

/// Критичность выводится из типа (отдельного поля в БД нет).
pub fn severity(kind: Option<&str>) -> (&'static str, Tone) {
    match kind.unwrap_or("other") {
        "foreign_object" | "equipment_failure" | "room_damage" => ("Критично", Tone::Danger),
        "drinker_issue" | "lighting" => ("Внимание", Tone::Warning),
        _ => ("Низкая", Tone::Neutral),
    }
}

/// Корпус и код ячейки: корпуса — группы по factory_id в порядке появления, буква — номер корпуса.
#[derive(Debug, Clone)]
pub struct CellLabel {
    pub building: String,
    pub code: String,
}

pub fn cell_labels(cells: &[Cell]) -> HashMap<String, CellLabel> {
    let mut order: Vec<&str> = Vec::new();
    for cell in cells {
        if !order.contains(&cell.factory_id.as_str()) {
            order.push(cell.factory_id.as_str());
        }
    }
    cells
        .iter()
        .map(|cell| {
            let index = order.iter().position(|f| *f == cell.factory_id).unwrap_or(0);
            let letter = (b'A' + (index as u8).min(25)) as char;
            (
                cell.id.clone(),
                CellLabel {
                    building: format!("Корпус {}", index + 1),
                    code: format!("{letter}-{}", cell.number),
                },
            )
        })
        .collect()
}

pub fn time_ago(at: Option<DateTime<Utc>>) -> String {
    let Some(at) = at else { return String::new() };
    let minutes = (Utc::now() - at).num_minutes().max(0);
    match minutes {
        0 => "только что".into(),
        1..=59 => format!("{minutes} мин назад"),
        60..=1439 => format!("{} ч назад", minutes / 60),
        1440..=2879 => "вчера".into(),
        _ => format!("{} дн назад", minutes / 1440),
    }
}

/// Уверенность ИИ (0..1) — ищем поля confidence / score / probability в ответе анализа.
pub fn ai_confidence(value: Option<&Value>) -> Option<f64> {
    fn walk(v: &Value) -> Option<f64> {
        match v {
            Value::Object(map) => {
                for key in ["confidence", "score", "probability"] {
                    if let Some(n) = map.get(key).and_then(Value::as_f64) {
                        return Some(if n > 1.0 { n / 100.0 } else { n });
                    }
                }
                map.values().find_map(walk)
            }
            Value::Array(items) => items.iter().find_map(walk),
            _ => None,
        }
    }
    value.and_then(walk)
}

/// Подпись объекта, найденного ИИ (label / class / name).
pub fn ai_label(value: Option<&Value>) -> Option<String> {
    fn walk(v: &Value) -> Option<String> {
        match v {
            Value::Object(map) => {
                for key in ["label", "class", "name", "object"] {
                    if let Some(s) = map.get(key).and_then(Value::as_str) {
                        return Some(s.to_string());
                    }
                }
                map.values().find_map(walk)
            }
            Value::Array(items) => items.iter().find_map(walk),
            _ => None,
        }
    }
    value.and_then(walk)
}

/// Рамка объекта [x, y, w, h] в долях кадра, если ИИ её вернул.
pub fn ai_bbox(value: Option<&Value>) -> Option<[f32; 4]> {
    fn walk(v: &Value) -> Option<[f32; 4]> {
        match v {
            Value::Object(map) => {
                for key in ["bbox", "box", "bounding_box"] {
                    if let Some(Value::Array(a)) = map.get(key) {
                        let nums: Vec<f32> = a.iter().filter_map(Value::as_f64).map(|n| n as f32).collect();
                        if nums.len() == 4 && nums.iter().all(|n| (0.0..=1.0).contains(n)) {
                            return Some([nums[0], nums[1], nums[2], nums[3]]);
                        }
                    }
                }
                map.values().find_map(walk)
            }
            Value::Array(items) => items.iter().find_map(walk),
            _ => None,
        }
    }
    value.and_then(walk)
}

/// Статус заявки для фильтров макета.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewState {
    Pending,
    Confirmed,
    Rejected,
}

/// pending → ожидает; accepted или resolved с исполнителем → подтверждена; resolved без исполнителя → отклонена.
pub fn review_state(incident: &Incident) -> ReviewState {
    match incident.status.as_deref() {
        Some("accepted") => ReviewState::Confirmed,
        Some("resolved") if incident.assigned_to.is_some() => ReviewState::Confirmed,
        Some("resolved") => ReviewState::Rejected,
        _ => ReviewState::Pending,
    }
}
