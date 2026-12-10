use std::env;

use crate::error::{AppError, Result};

/// Настройки подключения к Supabase.
///
/// Читаются из окружения (`.env` через `dotenvy`), значения по умолчанию
/// указывают на локальный стек Supabase.
#[derive(Clone, Debug)]
pub struct Config {
    pub supabase_url: String,
    pub supabase_anon_key: String,
    pub supabase_service_role_key: Option<String>,
    /// Учётные данные администратора для быстрого входа в десктопное приложение.
    pub admin_email: Option<String>,
    pub admin_password: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        dotenvy::dotenv().ok();

        let supabase_url = env::var("SUPABASE_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:54321".to_string());
        let supabase_anon_key = env::var("SUPABASE_ANON_KEY")
            .map_err(|_| AppError::Config("SUPABASE_ANON_KEY not set".to_string()))?;
        let supabase_service_role_key = env::var("SUPABASE_SERVICE_ROLE_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty());
        let admin_email = env::var("ADMIN_EMAIL").ok().filter(|v| !v.trim().is_empty());
        let admin_password = env::var("ADMIN_PASSWORD").ok().filter(|v| !v.trim().is_empty());

        Ok(Config {
            supabase_url,
            supabase_anon_key,
            supabase_service_role_key,
            admin_email,
            admin_password,
        })
    }

    /// Базовый URL без завершающего слэша.
    pub fn base(&self) -> String {
        self.supabase_url.trim_end_matches('/').to_string()
    }

    /// `.../auth/v1/<path>`
    pub fn auth_url(&self, path: &str) -> String {
        format!("{}/auth/v1/{}", self.base(), path)
    }

    /// `.../rest/v1/<table>`
    pub fn table_url(&self, table: &str) -> String {
        format!("{}/rest/v1/{}", self.base(), table)
    }

    /// WebSocket-эндпоинт Supabase Realtime (`vsn=2.0.0`, JSON-массивы).
    ///
    /// Схема `http` → `ws`, `https` → `wss`.
    pub fn realtime_ws_url(&self) -> String {
        let base = self.base();
        let ws = if let Some(rest) = base.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = base.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            base
        };
        format!(
            "{ws}/realtime/v1/websocket?apikey={}&vsn=2.0.0",
            self.supabase_anon_key
        )
    }

    /// Есть ли secret-ключ: без него недоступны admin-операции GoTrue
    /// (создание/удаление учётных записей сотрудников).
    pub fn has_service_role(&self) -> bool {
        self.supabase_service_role_key.is_some()
    }

    /// Заглушка для старта приложения, когда окружение не настроено:
    /// приложение показывает ошибку конфигурации на экране входа.
    pub fn placeholder() -> Self {
        Self {
            supabase_url: "http://127.0.0.1:54321".to_string(),
            supabase_anon_key: String::new(),
            supabase_service_role_key: None,
            admin_email: None,
            admin_password: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config {
            supabase_url: "http://127.0.0.1:54321/".into(),
            supabase_anon_key: "sb_publishable_test".into(),
            supabase_service_role_key: None,
        }
    }

    #[test]
    fn base_strips_trailing_slash() {
        assert_eq!(cfg().base(), "http://127.0.0.1:54321");
    }

    #[test]
    fn table_url_points_at_postgrest() {
        assert_eq!(
            cfg().table_url("incidents"),
            "http://127.0.0.1:54321/rest/v1/incidents"
        );
    }

    #[test]
    fn realtime_url_converts_scheme_and_keeps_key() {
        let url = cfg().realtime_ws_url();
        assert!(
            url.starts_with("ws://127.0.0.1:54321/realtime/v1/websocket?apikey=sb_publishable_test&vsn=2.0.0"),
            "{url}"
        );
    }

    #[test]
    fn realtime_url_uses_wss_for_https() {
        let mut c = cfg();
        c.supabase_url = "https://example.supabase.co".into();
        assert!(c.realtime_ws_url().starts_with("wss://example.supabase.co/"));
    }

    #[test]
    fn service_role_presence() {
        assert!(!cfg().has_service_role());
        let mut c = cfg();
        c.supabase_service_role_key = Some("secret".into());
        assert!(c.has_service_role());
    }
}
