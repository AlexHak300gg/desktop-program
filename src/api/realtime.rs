//! Клиент Supabase Realtime (Phoenix-протокол, `vsn=2.0.0`).
//!
//! Формат кадра — JSON-массив `[join_ref, ref, topic, event, payload]`.
//! Подписываемся на `postgres_changes` для `sensor_readings`, `incidents`
//! и `notifications`; события отдаются в UI через канал `Response`.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::connect_async;

use crate::config::Config;
use crate::error::{AppError, Result};

use super::models::DbChange;
use super::{RealtimeStatus, Response};

/// Топик канала: имя произвольное, фильтры таблиц уходят в payload join-а.
const TOPIC: &str = "realtime:desktop_monitor";

/// Декодированный кадр Phoenix.
#[derive(Debug, Clone, PartialEq)]
pub struct WireMsg {
    pub join_ref: Option<String>,
    pub ref_id: Option<String>,
    pub topic: String,
    pub event: String,
    pub payload: Value,
}

/// Сериализация кадра: `[join_ref, ref, topic, event, payload]`.
pub fn encode_msg(join_ref: Option<&str>, ref_id: &str, topic: &str, event: &str, payload: &Value) -> String {
    json!([join_ref, ref_id, topic, event, payload]).to_string()
}

/// Разбор входящего кадра.
pub fn decode_msg(raw: &str) -> Option<WireMsg> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let arr = value.as_array()?;
    if arr.len() < 5 {
        return None;
    }
    Some(WireMsg {
        join_ref: arr[0].as_str().map(str::to_string),
        ref_id: arr[1].as_str().map(str::to_string),
        topic: arr[2].as_str()?.to_string(),
        event: arr[3].as_str()?.to_string(),
        payload: arr[4].clone(),
    })
}

/// Payload `phx_join`: фильтры postgres_changes + access-token пользователя.
pub fn join_payload(token: &str) -> Value {
    json!({
        "access_token": token,
        "config": {
            "postgres_changes": [
                { "event": "INSERT", "schema": "public", "table": "sensor_readings" },
                { "event": "*", "schema": "public", "table": "incidents" },
                { "event": "*", "schema": "public", "table": "notifications" }
            ],
            "broadcast": { "self": false, "echo": false },
            "presence": { "key": "", "enabled": false },
            "private": false
        }
    })
}

/// Разбор события `postgres_changes`: `{ids: [...], data: {...}}`.
///
/// `data.record` — новая строка (INSERT/UPDATE), `data.old_record` — старая
/// (UPDATE/DELETE). Поддерживаем и плоский вариант без обёртки `data`.
pub fn parse_postgres_change(payload: &Value) -> Option<DbChange> {
    let data = payload.get("data").filter(|v| !v.is_null()).unwrap_or(payload);
    let table = data.get("table")?.as_str()?.to_string();
    let kind = data
        .get("type")
        .or_else(|| data.get("eventType"))?
        .as_str()?
        .to_uppercase();
    let pick = |keys: &[&str]| -> Option<Value> {
        keys.iter()
            .find_map(|k| data.get(*k))
            .filter(|v| !v.is_null())
            .cloned()
    };
    let record = pick(&["record", "new"]);
    let old_record = pick(&["old_record", "old"]);
    Some(DbChange {
        table,
        kind,
        record,
        old_record,
    })
}

/// Запущенное подключение Realtime: можно остановить и дождаться завершения.
pub struct RealtimeTask {
    stop: watch::Sender<bool>,
    handle: JoinHandle<()>,
}

impl RealtimeTask {
    pub fn abort(self) {
        let _ = self.stop.send(true);
        self.handle.abort();
    }
}

/// Поднимает фоновую задачу с переподключением и heartbeat.
pub fn spawn(
    cfg: Config,
    token: String,
    tx: std::sync::mpsc::Sender<Response>,
) -> RealtimeTask {
    let (stop_tx, stop_rx) = watch::channel(false);
    let handle = tokio::spawn(connection_supervisor(cfg, token, tx, stop_rx));
    RealtimeTask {
        stop: stop_tx,
        handle,
    }
}

async fn connection_supervisor(
    cfg: Config,
    token: String,
    tx: std::sync::mpsc::Sender<Response>,
    mut stop_rx: watch::Receiver<bool>,
) {
    let mut attempt: u32 = 0;
    loop {
        if *stop_rx.borrow() {
            return;
        }
        let _ = tx.send(Response::RealtimeStatus(RealtimeStatus::Connecting));
        let result = session_loop(&cfg, &token, &tx, &mut stop_rx).await;
        if *stop_rx.borrow() {
            return;
        }
        attempt = attempt.saturating_add(1);
        let detail = match &result {
            Ok(()) => "соединение закрыто".to_string(),
            Err(e) => e.short(),
        };
        let _ = tx.send(Response::RealtimeStatus(RealtimeStatus::Reconnecting(
            format!("переподключение ({attempt}): {detail}"),
        )));
        let delay = Duration::from_millis(1000 * u64::from(attempt.min(5)));
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = stop_rx.changed() => return,
        }
    }
}

async fn session_loop(
    cfg: &Config,
    token: &str,
    tx: &std::sync::mpsc::Sender<Response>,
    stop_rx: &mut watch::Receiver<bool>,
) -> Result<()> {
    let url = cfg.realtime_ws_url();
    let (ws, _) = connect_async(&url)
        .await
        .map_err(|e| AppError::Ws(e.to_string()))?;
    let (mut sink, mut stream) = ws.split();

    let mut counter: u64 = 0;
    let mut next_ref = || {
        counter += 1;
        counter.to_string()
    };

    let join = encode_msg(Some("1"), &next_ref(), TOPIC, "phx_join", &join_payload(token));
    sink.send(Message::Text(join))
        .await
        .map_err(|e| AppError::Ws(e.to_string()))?;

    let mut heartbeat = tokio::time::interval(Duration::from_secs(30));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await; // первый тик мгновенный — пропускаем

    loop {
        #[allow(clippy::large_enum_variant)]
        enum Event {
            Stop,
            Heartbeat,
            Incoming(Option<std::result::Result<Message, tokio_tungstenite::tungstenite::Error>>),
        }

        let event = tokio::select! {
            _ = stop_rx.changed() => Event::Stop,
            _ = heartbeat.tick() => Event::Heartbeat,
            msg = stream.next() => Event::Incoming(msg),
        };

        match event {
            Event::Stop => {
                let _ = sink.send(Message::Close(None)).await;
                return Ok(());
            }
            Event::Heartbeat => {
                let ping = encode_msg(None, &next_ref(), "phoenix", "heartbeat", &json!({}));
                sink.send(Message::Text(ping))
                    .await
                    .map_err(|e| AppError::Ws(e.to_string()))?;
            }
            Event::Incoming(Some(Ok(Message::Text(text)))) => {
                handle_frame(&text, tx)?;
            }
            Event::Incoming(Some(Ok(Message::Ping(payload)))) => {
                sink.send(Message::Pong(payload))
                    .await
                    .map_err(|e| AppError::Ws(e.to_string()))?;
            }
            Event::Incoming(Some(Ok(Message::Close(_)))) | Event::Incoming(None) => return Ok(()),
            Event::Incoming(Some(Err(e))) => return Err(AppError::Ws(e.to_string())),
            Event::Incoming(Some(Ok(_))) => {}
        }
    }
}

/// Обработка входящего кадра. `Err` прерывает сессию → переподключение.
fn handle_frame(text: &str, tx: &std::sync::mpsc::Sender<Response>) -> Result<()> {
    let Some(msg) = decode_msg(text) else {
        return Ok(());
    };
    match msg.event.as_str() {
        "phx_reply" => {
            let status = msg.payload.get("status").and_then(Value::as_str).unwrap_or("");
            if msg.topic == TOPIC && msg.join_ref.is_some() {
                match status {
                    "error" | "timeout" => {
                        let detail = msg
                            .payload
                            .get("response")
                            .map(|r| r.to_string())
                            .unwrap_or_else(|| status.to_string());
                        return Err(AppError::Ws(format!("join отклонён: {detail}")));
                    }
                    _ => {}
                }
            }
        }
        "system" if msg.topic == TOPIC && msg.payload["extension"] == "postgres_changes" => {
            match msg.payload["status"].as_str() {
                Some("ok") => {
                    let _ = tx.send(Response::RealtimeStatus(RealtimeStatus::Subscribed));
                }
                Some("error") => {
                    let detail = msg.payload["message"].as_str().unwrap_or("подписка отклонена");
                    return Err(AppError::Ws(detail.to_string()));
                }
                _ => {}
            }
        }
        "postgres_changes" => {
            if let Some(change) = parse_postgres_change(&msg.payload) {
                let _ = tx.send(Response::RealtimeChange(change));
            }
        }
        "phx_error" if msg.topic == TOPIC => {
            return Err(AppError::Ws("канал закрыт сервером (phx_error)".into()));
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let payload = join_payload("jwt-token");
        let encoded = encode_msg(Some("1"), "7", TOPIC, "phx_join", &payload);
        let decoded = decode_msg(&encoded).expect("decode");
        assert_eq!(decoded.join_ref.as_deref(), Some("1"));
        assert_eq!(decoded.ref_id.as_deref(), Some("7"));
        assert_eq!(decoded.topic, TOPIC);
        assert_eq!(decoded.event, "phx_join");
        assert_eq!(decoded.payload, payload);
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(decode_msg("not json").is_none());
        assert!(decode_msg(r#"["a","b"]"#).is_none());
        assert!(decode_msg(r#"[1,2,3,4,5,6]"#).is_none());
    }

    #[test]
    fn join_payload_contains_filters_and_token() {
        let payload = join_payload("jwt");
        assert_eq!(payload["access_token"], "jwt");
        let filters = payload["config"]["postgres_changes"].as_array().unwrap();
        assert_eq!(filters.len(), 3);
        assert_eq!(filters[0]["table"], "sensor_readings");
        assert_eq!(filters[1]["event"], "*");
    }

    #[test]
    fn parses_wrapped_postgres_change() {
        let payload = json!({
            "ids": [1],
            "data": {
                "schema": "public",
                "table": "sensor_readings",
                "type": "INSERT",
                "commit_timestamp": "2026-10-09T21:00:00+00:00",
                "errors": null,
                "columns": [{"name": "value", "type": "float8"}],
                "record": {"id": 5, "sensor_id": "s1", "value": 21.5}
            }
        });
        let change = parse_postgres_change(&payload).expect("parse");
        assert_eq!(change.table, "sensor_readings");
        assert!(change.is_insert());
        assert_eq!(change.record.as_ref().unwrap()["value"], 21.5);
        assert!(change.old_record.is_none());
    }

    #[test]
    fn parses_flat_postgres_change_with_delete() {
        let payload = json!({
            "table": "incidents",
            "eventType": "DELETE",
            "old_record": {"id": "abc"}
        });
        let change = parse_postgres_change(&payload).expect("parse");
        assert_eq!(change.table, "incidents");
        assert!(change.is_delete());
        assert_eq!(change.old_record.as_ref().unwrap()["id"], "abc");
    }

    #[test]
    fn ignores_unrelated_frames() {
        assert!(decode_msg(r#"[null,null,"phoenix","phx_reply",{"status":"ok"}]"#).is_some());
        assert!(parse_postgres_change(&json!({"foo": 1})).is_none());
    }
}
