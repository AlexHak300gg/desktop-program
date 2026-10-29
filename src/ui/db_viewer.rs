//! Раздел «Таблицы БД»: просмотр сырых строк любых таблиц (DBViewer из ТЗ).

use eframe::egui;
use serde_json::Value;

use crate::api::Command;

use super::ScreenCtx;

const TABLES: [&str; 7] = [
    "factories",
    "cells",
    "sensors",
    "sensor_readings",
    "incidents",
    "notifications",
    "profiles",
];

pub struct DbState {
    pub loading: bool,
    pub error: Option<String>,
    table: String,
    limit: i64,
    rows: Vec<Value>,
    loaded_table: Option<String>,
}

impl Default for DbState {
    fn default() -> Self {
        Self {
            loading: false,
            error: None,
            table: "incidents".to_string(),
            limit: 100,
            rows: Vec::new(),
            loaded_table: None,
        }
    }
}

impl DbState {
    pub fn set_rows(&mut self, table: String, rows: Vec<Value>) {
        self.rows = rows;
        self.loaded_table = Some(table.clone());
        self.table = table;
        self.error = None;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        let p = super::theme::palette(ui.ctx());
        super::widgets::page_header(
            ui,
            "База данных",
            |ui| {
                ui.label(super::widgets::text("Просмотр таблиц Supabase", 14.0, egui::FontFamily::Proportional, p.text_secondary));
            },
            |_| {},
        );
        egui::Frame::none()
            .inner_margin(egui::Margin { left: 32.0, right: 32.0, top: 0.0, bottom: 32.0 })
            .show(ui, |ui| self.body(ui, ctx));
    }

    fn body(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("db_table")
                .selected_text(&self.table)
                .width(180.0)
                .show_ui(ui, |ui| {
                    for table in TABLES {
                        ui.selectable_value(&mut self.table, table.to_string(), table);
                    }
                });
            ui.add(
                egui::DragValue::new(&mut self.limit)
                    .range(10..=1000)
                    .suffix(" строк"),
            );
            if ui
                .add_enabled(!self.loading, egui::Button::new("Загрузить"))
                .clicked()
            {
                self.loading = true;
                self.error = None;
                let token = ctx.token();
                ctx.backend.send(Command::LoadTable {
                    token,
                    table: self.table.clone(),
                    limit: self.limit,
                });
            }
            if self.loading {
                ui.spinner();
            }
        });

        if let Some(error) = &self.error {
            ui.add_space(4.0);
            ui.colored_label(egui::Color32::from_rgb(240, 110, 110), error);
        }

        ui.add_space(6.0);

        if self.rows.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(match &self.loaded_table {
                    Some(table) if self.loading => format!("Загрузка {table}…"),
                    Some(table) => format!("Таблица {table} пуста."),
                    None => "Выбери таблицу и нажми «Загрузить».".to_string(),
                });
            });
            return;
        }

        ui.horizontal(|ui| {
            let p = super::theme::palette(ui.ctx());
            let table = self.loaded_table.clone().unwrap_or_else(|| self.table.clone());
            let count = format!("строк: {}", self.rows.len());
            super::widgets::meta_row(ui, &[&table, &count], 12.0, egui::FontFamily::Proportional, p.text_secondary);
        });
        ui.add_space(4.0);

        let columns = collect_columns(&self.rows);
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("db_grid")
                .num_columns(columns.len().max(1))
                .striped(true)
                .spacing([14.0, 3.0])
                .min_col_width(70.0)
                .show(ui, |ui| {
                    for column in &columns {
                        ui.label(egui::RichText::new(column).strong().small());
                    }
                    ui.end_row();

                    for row in &self.rows {
                        for column in &columns {
                            let text = row
                                .get(column)
                                .map(cell_text)
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(egui::RichText::new(text).monospace().small());
                        }
                        ui.end_row();
                    }
                });
        });
    }
}

/// Колонки = объединение ключей строк, порядок — по первому появлению.
fn collect_columns(rows: &[Value]) -> Vec<String> {
    let mut columns: Vec<String> = Vec::new();
    for row in rows {
        if let Some(object) = row.as_object() {
            for key in object.keys() {
                if !columns.iter().any(|c| c == key) {
                    columns.push(key.clone());
                }
            }
        }
    }
    columns
}

fn cell_text(value: &Value) -> String {
    let text = match value {
        Value::Null => "—".to_string(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    };
    const MAX: usize = 80;
    if text.chars().count() > MAX {
        let cut: String = text.chars().take(MAX).collect();
        format!("{cut}…")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn columns_union_all_keys_without_duplicates() {
        let rows = vec![
            json!({"b": 1, "a": 2}),
            json!({"c": 3, "a": 4}),
            json!({"b": 5}),
        ];
        let columns = collect_columns(&rows);
        assert_eq!(columns, vec!["a", "b", "c"]);
        assert_eq!(columns.len(), 3);
    }

    #[test]
    fn cell_text_truncates_long_strings() {
        let long = Value::String("ю".repeat(200));
        let text = cell_text(&long);
        assert!(text.chars().count() <= 81, "{}", text.chars().count());
        assert!(text.ends_with('…'));
        assert_eq!(cell_text(&Value::Null), "—");
    }
}
