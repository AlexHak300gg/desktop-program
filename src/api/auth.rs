//! Авторизация через Supabase Auth (GoTrue): вход, обновление токена, профиль.

use chrono::{Duration, Utc};
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::config::Config;
use crate::error::{AppError, Result};

use super::models::Session;
use super::rest::RestClient;

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    user: Option<AuthUser>,
}

#[derive(Debug, Deserialize)]
struct AuthUser {
    id: String,
    #[serde(default)]
    email: Option<String>,
}

/// Вход по email/паролю + загрузка профиля (ФИО, роль).
pub async fn sign_in(
    cfg: &Config,
    client: &Client,
    rest: &RestClient,
    email: &str,
    password: &str,
) -> Result<Session> {
    let body = json!({ "email": email.trim(), "password": password });
    let token = request_token(cfg, client, "password", body).await?;
    let mut session = build_session(token, None)?;

    if let Ok(Some(profile)) = rest.own_profile(&session.access_token, &session.user_id).await {
        session.full_name = profile.full_name;
        session.role = profile.role;
    }
    Ok(session)
}

/// Обновление access-token по refresh-token.
pub async fn refresh(cfg: &Config, client: &Client, refresh_token: &str) -> Result<Session> {
    let body = json!({ "refresh_token": refresh_token });
    let token = request_token(cfg, client, "refresh_token", body).await?;
    build_session(token, Some(refresh_token))
}

async fn request_token(
    cfg: &Config,
    client: &Client,
    grant: &str,
    body: serde_json::Value,
) -> Result<TokenResponse> {
    let url = cfg.auth_url(&format!("token?grant_type={grant}"));
    let resp = client
        .post(url)
        .header("apikey", &cfg.supabase_anon_key)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&body)
        .send()
        .await?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let msg = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("error_description")
                    .or_else(|| v.get("msg"))
                    .or_else(|| v.get("message"))
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| text.chars().take(300).collect());
        return Err(AppError::Auth(format!("{}: {}", status.as_u16(), msg)));
    }
    Ok(serde_json::from_str(&text)?)
}

fn build_session(token: TokenResponse, prev_refresh: Option<&str>) -> Result<Session> {
    let user = token
        .user
        .ok_or_else(|| AppError::Auth("Ответ авторизации без пользователя".into()))?;
    let refresh_token = token
        .refresh_token
        .or_else(|| prev_refresh.map(str::to_string))
        .ok_or_else(|| AppError::Auth("Ответ авторизации без refresh_token".into()))?;
    let expires_in = token.expires_in.unwrap_or(3600);
    Ok(Session {
        user_id: user.id,
        email: user.email.unwrap_or_default(),
        access_token: token.access_token,
        refresh_token,
        expires_at: Utc::now() + Duration::seconds(expires_in),
        full_name: None,
        role: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_built_from_token_response() {
        let raw = r#"{
            "access_token": "a.b.c",
            "token_type": "bearer",
            "expires_in": 3600,
            "refresh_token": "r1",
            "user": {"id": "uid-1", "email": "op@farm.local"}
        }"#;
        let parsed: TokenResponse = serde_json::from_str(raw).unwrap();
        let session = build_session(parsed, None).unwrap();
        assert_eq!(session.user_id, "uid-1");
        assert_eq!(session.email, "op@farm.local");
        assert_eq!(session.refresh_token, "r1");
        assert!(!session.expires_soon());
    }

    #[test]
    fn refresh_keeps_previous_refresh_token_when_absent() {
        let raw = r#"{"access_token":"a","expires_in":60,"user":{"id":"u"}}"#;
        let parsed: TokenResponse = serde_json::from_str(raw).unwrap();
        let session = build_session(parsed, Some("old-refresh")).unwrap();
        assert_eq!(session.refresh_token, "old-refresh");
        assert!(session.expires_soon());
    }

    #[test]
    fn token_response_without_user_is_an_error() {
        let raw = r#"{"access_token":"a","refresh_token":"r"}"#;
        let parsed: TokenResponse = serde_json::from_str(raw).unwrap();
        assert!(build_session(parsed, None).is_err());
    }
}
