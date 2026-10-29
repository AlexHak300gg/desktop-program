use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub full_name: Option<String>,
    pub role: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

/// Справочник птицефабрик (в UI не редактируется — только просмотр в DB Viewer).
#[allow(dead_code)]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Factory {
    pub id: String,
    pub name: String,
    pub address: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cell {
    pub id: String,
    pub factory_id: String,
    pub number: i32,
    pub status: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sensor {
    pub id: String,
    pub cell_id: String,
    pub r#type: Option<String>,
    pub status: Option<String>,
    pub config_json: Option<serde_json::Value>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SensorReading {
    pub id: i64,
    pub sensor_id: String,
    pub value: f64,
    pub timestamp: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Incident {
    pub id: String,
    pub cell_id: String,
    pub reporter_id: Option<String>,
    pub description: Option<String>,
    pub media_url: Option<String>,
    pub ai_analysis_json: Option<serde_json::Value>,
    pub status: Option<String>,
    pub assigned_to: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub incident_type: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// Уведомления (показываются в журнале по событию Realtime).
#[allow(dead_code)]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notification {
    pub id: String,
    pub user_id: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub incident_id: Option<String>,
    pub is_read: Option<bool>,
    pub created_at: Option<DateTime<Utc>>,
}

/// Активная сессия пользователя (Supabase Auth).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub user_id: String,
    pub email: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Момент истечения access-token.
    pub expires_at: DateTime<Utc>,
    pub full_name: Option<String>,
    pub role: Option<String>,
}

impl Session {
    /// Администратор имеет полный доступ (см. RLS-политики).
    pub fn is_admin(&self) -> bool {
        self.role.as_deref() == Some("admin")
    }

    /// Имя для отображения (ФИО, иначе email).
    pub fn display_name(&self) -> &str {
        match self.full_name.as_deref() {
            Some(name) if !name.trim().is_empty() => name,
            _ => &self.email,
        }
    }

    /// Пора ли обновлять access-token (осталось меньше 5 минут).
    pub fn expires_soon(&self) -> bool {
        self.expires_at - chrono::Duration::minutes(5) < Utc::now()
    }
}

/// Изменение таблицы, пришедшее через Realtime (`postgres_changes`).
#[derive(Clone, Debug)]
pub struct DbChange {
    /// Имя таблицы (`sensor_readings`, `incidents`, ...).
    pub table: String,
    /// `INSERT` / `UPDATE` / `DELETE`.
    pub kind: String,
    /// Новая строка (для INSERT/UPDATE; для DELETE — пусто).
    pub record: Option<serde_json::Value>,
    /// Старая строка (для UPDATE/DELETE).
    pub old_record: Option<serde_json::Value>,
}

impl DbChange {
    pub fn is_insert(&self) -> bool {
        self.kind.eq_ignore_ascii_case("INSERT")
    }

    pub fn is_delete(&self) -> bool {
        self.kind.eq_ignore_ascii_case("DELETE")
    }
}

/// Короткий идентификатор для списков UI.
pub fn short_id(id: &str) -> String {
    let id = id.trim_matches(|c| c == '{' || c == '}');
    id.get(..8).map(|s| s.to_string()).unwrap_or_else(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_id_takes_first_8_chars() {
        assert_eq!(short_id("12345678-aaaa-bbbb-cccc-000000000000"), "12345678");
    }

    #[test]
    fn session_role_and_expiry() {
        let mut s = Session {
            user_id: "u".into(),
            email: "a@b.c".into(),
            access_token: "t".into(),
            refresh_token: "r".into(),
            expires_at: Utc::now() + chrono::Duration::minutes(30),
            full_name: None,
            role: Some("admin".into()),
        };
        assert!(s.is_admin());
        assert!(!s.expires_soon());
        s.expires_at = Utc::now() + chrono::Duration::minutes(1);
        assert!(s.expires_soon());
    }
}
