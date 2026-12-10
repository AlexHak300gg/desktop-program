//! Тонкая обёртка над Supabase REST API (PostgREST) и GoTrue admin API.

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, CONTENT_TYPE};

/// Заголовок PostgREST `Prefer: return=representation`.
const PREFER: HeaderName = HeaderName::from_static("prefer");
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::config::Config;
use crate::error::{AppError, Result};

use super::models::{Cell, Incident, Profile, Sensor, SensorReading};

/// Клиент REST-слоя. Один на все запросы, создаётся в async-рантайме.
#[derive(Clone)]
pub struct RestClient {
    cfg: Config,
    client: Client,
}

impl RestClient {
    pub fn new(cfg: Config, client: Client) -> Self {
        Self { cfg, client }
    }

    fn bearer(&self, token: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            reqwest::header::HeaderName::from_static("apikey"),
            HeaderValue::from_str(&self.cfg.supabase_anon_key)
                .unwrap_or_else(|_| HeaderValue::from_static("")),
        );
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {token}"))
                .unwrap_or_else(|_| HeaderValue::from_static("Bearer")),
        );
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers
    }

    async fn get_json<T: DeserializeOwned>(&self, url: &str, token: &str) -> Result<T> {
        let resp = self
            .client
            .get(url)
            .headers(self.bearer(token))
            .send()
            .await?;
        parse_response(resp).await
    }

    async fn send_json<T: DeserializeOwned>(
        &self,
        req: reqwest::RequestBuilder,
        token: &str,
    ) -> Result<T> {
        let resp = req.headers(self.bearer(token)).send().await?;
        parse_response(resp).await
    }

    /// `GET /rest/v1/<table>?<query>` → массив строк.
    async fn list<T: DeserializeOwned>(&self, table: &str, query: &str, token: &str) -> Result<Vec<T>> {
        check_table(table)?;
        let url = if query.is_empty() {
            self.cfg.table_url(table)
        } else {
            format!("{}?{query}", self.cfg.table_url(table))
        };
        self.get_json(&url, token).await
    }

    // ---------------- profiles ----------------

    /// Профиль текущего пользователя (RLS: чтение своей записи).
    pub async fn own_profile(&self, token: &str, user_id: &str) -> Result<Option<Profile>> {
        let rows: Vec<Profile> = self
            .list(
                "profiles",
                &format!("select=*&id=eq.{user_id}&limit=1"),
                token,
            )
            .await?;
        Ok(rows.into_iter().next())
    }

    /// Список сотрудников (RLS: админ видит всех; остальные — только себя).
    pub async fn list_profiles(&self, token: &str) -> Result<Vec<Profile>> {
        self.list("profiles", "select=*&order=created_at.desc", token)
            .await
    }

    /// Обновление ФИО/роли (RLS: админ или своя запись; роль — только админ).
    pub async fn update_profile(
        &self,
        token: &str,
        id: &str,
        full_name: Option<&str>,
        role: Option<&str>,
    ) -> Result<Profile> {
        let mut patch = serde_json::Map::new();
        if let Some(name) = full_name {
            patch.insert("full_name".into(), Value::String(name.to_string()));
        }
        if let Some(role) = role {
            patch.insert("role".into(), Value::String(role.to_string()));
        }
        let url = format!("{}?id=eq.{id}", self.cfg.table_url("profiles"));
        let req = self
            .client
            .patch(&url)
            .header(PREFER, "return=representation")
            .json(&Value::Object(patch));
        let rows: Vec<Profile> = self.send_json(req, token).await?;
        rows.into_iter()
            .next()
            .ok_or_else(|| AppError::Api("Профиль не найден после обновления".into()))
    }

    /// Создание учётной записи сотрудника (GoTrue admin API, service-role ключ).
    /// Триггер `handle_new_user` создаёт строку в `profiles` с указанной ролью.
    pub async fn create_user(
        &self,
        email: &str,
        password: &str,
        full_name: &str,
        role: &str,
    ) -> Result<String> {
        let key = self.service_key()?;
        let url = self.cfg.auth_url("admin/users");
        let body = json!({
            "email": email,
            "password": password,
            "email_confirm": true,
            "app_metadata": { "role": role },
            "user_metadata": { "full_name": full_name },
        });
        let resp = self
            .client
            .post(url)
            .header("apikey", &key)
            .header(AUTHORIZATION, format!("Bearer {key}"))
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await?;
        let user: Value = parse_response(resp).await?;
        user.get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| AppError::Api("GoTrue не вернул id пользователя".into()))
    }

    /// Удаление учётной записи сотрудника (GoTrue admin API, service-role ключ).
    pub async fn delete_user(&self, id: &str) -> Result<()> {
        let key = self.service_key()?;
        let url = self.cfg.auth_url(&format!("admin/users/{id}"));
        let resp = self
            .client
            .delete(url)
            .header("apikey", &key)
            .header(AUTHORIZATION, format!("Bearer {key}"))
            .send()
            .await?;
        if resp.status().is_success() || resp.status().as_u16() == 404 {
            Ok(())
        } else {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            Err(AppError::Api(format!("{status}: {}", message_of(&text))))
        }
    }

    fn service_key(&self) -> Result<String> {
        self.cfg
            .supabase_service_role_key
            .clone()
            .ok_or_else(|| {
                AppError::Config(
                    "SUPABASE_SERVICE_ROLE_KEY не задан — создание/удаление \
                     сотрудников доступны только с secret-ключом"
                        .into(),
                )
            })
    }

    // ---------------- справочники ----------------

    pub async fn list_cells(&self, token: &str) -> Result<Vec<Cell>> {
        self.list("cells", "select=*&order=number.asc", token).await
    }

    pub async fn list_sensors(&self, token: &str) -> Result<Vec<Sensor>> {
        self.list("sensors", "select=*&order=created_at.asc", token)
            .await
    }

    pub async fn list_incidents(&self, token: &str) -> Result<Vec<Incident>> {
        self.list("incidents", "select=*&order=created_at.desc", token)
            .await
    }

    /// Последние показания датчиков (по убыванию времени), опционально одного датчика.
    pub async fn list_readings(
        &self,
        token: &str,
        sensor_id: Option<&str>,
        limit: i64,
    ) -> Result<Vec<SensorReading>> {
        let mut query = format!("select=*&order=timestamp.desc&limit={limit}");
        if let Some(id) = sensor_id {
            query.push_str(&format!("&sensor_id=eq.{id}"));
        }
        self.list("sensor_readings", &query, token).await
    }

    // ---------------- инциденты ----------------

    /// Создание инцидента: оператор подаёт заявку от своего имени.
    pub async fn create_incident(
        &self,
        token: &str,
        cell_id: &str,
        description: &str,
        incident_type: &str,
        latitude: Option<f64>,
        longitude: Option<f64>,
    ) -> Result<Incident> {
        let url = self.cfg.table_url("incidents");
        let mut body = serde_json::Map::new();
        body.insert("cell_id".into(), Value::String(cell_id.to_string()));
        body.insert("description".into(), Value::String(description.to_string()));
        body.insert("incident_type".into(), Value::String(incident_type.to_string()));
        if let Some(lat) = latitude {
            body.insert("latitude".into(), Value::from(lat));
        }
        if let Some(lon) = longitude {
            body.insert("longitude".into(), Value::from(lon));
        }
        let req = self
            .client
            .post(&url)
            .header(PREFER, "return=representation")
            .json(&Value::Object(body));
        let rows: Vec<Incident> = self.send_json(req, token).await?;
        rows.into_iter()
            .next()
            .ok_or_else(|| AppError::Api("Инцидент не создан".into()))
    }

    /// Обновление инцидента: `{"status": "...", "assigned_to": null | "<uuid>"}`.
    pub async fn update_incident(
        &self,
        token: &str,
        id: &str,
        patch: &Value,
    ) -> Result<Incident> {
        let url = format!("{}?id=eq.{id}", self.cfg.table_url("incidents"));
        let req = self
            .client
            .patch(&url)
            .header(PREFER, "return=representation")
            .json(patch);
        let rows: Vec<Incident> = self.send_json(req, token).await?;
        rows.into_iter()
            .next()
            .ok_or_else(|| AppError::Api("Инцидент не найден после обновления".into()))
    }

    /// Патч назначения исполнителя (`assigned_to: null` снимает назначение).
    pub fn assignment_patch(assigned_to: Option<&str>) -> Value {
        json!({ "assigned_to": assigned_to })
    }

    /// Патч статуса инцидента.
    pub fn status_patch(status: &str) -> Value {
        json!({ "status": status })
    }

    /// Патч «статус + снятие назначения» (отклонение инцидента).
    pub fn reject_patch() -> Value {
        json!({ "status": "resolved", "assigned_to": Value::Null })
    }

    // ---------------- произвольная таблица (DB Viewer) ----------------

    pub async fn table_rows(&self, token: &str, table: &str, limit: i64) -> Result<Vec<Value>> {
        let query = format!("select=*&limit={limit}");
        self.list(table, &query, token).await
    }
}

/// Разбор ответа PostgREST/GoTrue: тело + статус → `T` или `[AppError]`.
async fn parse_response<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T> {
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.is_success() {
        if text.trim().is_empty() {
            return Err(AppError::Api("Пустой ответ сервера".into()));
        }
        Ok(serde_json::from_str(&text)?)
    } else {
        Err(error_from(status.as_u16(), &text))
    }
}

fn error_from(status: u16, body: &str) -> AppError {
    let msg = message_of(body);
    match status {
        401 | 403 => AppError::Auth(format!("{status}: {msg}")),
        _ => AppError::Api(format!("{status}: {msg}")),
    }
}

/// Достаёт человекочитаемое сообщение из тела ошибки PostgREST/GoTrue.
fn message_of(body: &str) -> String {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let msg = parsed.as_ref().and_then(|v| {
        v.get("message")
            .or_else(|| v.get("error_description"))
            .or_else(|| v.get("error"))
            .or_else(|| v.get("details"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    match msg {
        Some(m) if !m.trim().is_empty() => m,
        _ => body.chars().take(300).collect::<String>().trim().to_string(),
    }
}

/// Имена таблиц допускают только `[a-z_]` — защита от подстановки в URL.
fn check_table(table: &str) -> Result<()> {
    let ok = !table.is_empty()
        && table.len() <= 64
        && table
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(AppError::Api(format!("Недопустимое имя таблицы: {table}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_names_are_validated() {
        assert!(check_table("sensor_readings").is_ok());
        assert!(check_table("profiles").is_ok());
        assert!(check_table("incidents;drop").is_err());
        assert!(check_table("").is_err());
        assert!(check_table("Profiles").is_err());
    }

    #[test]
    fn error_message_extracted_from_postgrest_body() {
        let body = r#"{"code":"42501","details":null,"hint":null,"message":"permission denied"}"#;
        assert_eq!(message_of(body), "permission denied");
        assert!(matches!(error_from(401, body), AppError::Auth(_)));
        assert!(matches!(error_from(500, body), AppError::Api(_)));
    }

    #[test]
    fn error_message_falls_back_to_raw_body() {
        assert_eq!(message_of("boom"), "boom");
    }

    #[test]
    fn patch_builders() {
        assert_eq!(RestClient::status_patch("accepted"), json!({"status": "accepted"}));
        assert_eq!(
            RestClient::assignment_patch(Some("abc")),
            json!({"assigned_to": "abc"})
        );
        assert_eq!(RestClient::assignment_patch(None), json!({"assigned_to": null}));
        assert_eq!(
            RestClient::reject_patch(),
            json!({"status": "resolved", "assigned_to": null})
        );
    }
}
