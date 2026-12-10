//! Интеграционный тест «вживую»: auth → REST → Realtime.
//!
//! Требуется запущенный локальный Supabase (`supabase start`) и ключи в `.env`.
//! Запуск: `cargo test -- --ignored --nocapture`.
//! Без запущенного стека падает с внятной подсказкой (тест игнорируется по умолчанию).

use std::sync::mpsc;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::{json, Value};

use super::models::Session;
use super::rest::RestClient;
use super::{auth, realtime, Backend, Command, Config, RealtimeStatus, Response};

const PASSWORD: &str = "LiveTest123!";

struct Stack {
    cfg: Config,
    client: Client,
}

impl Stack {
    fn new() -> Self {
        let cfg = Config::from_env().expect("не задан SUPABASE_ANON_KEY (.env)");
        let client = Client::new();
        Self { cfg, client }
    }

    fn service_key(&self) -> String {
        self.cfg
            .supabase_service_role_key
            .clone()
            .expect("нужен SUPABASE_SERVICE_ROLE_KEY в .env")
    }

    /// Запрос от имени service-role (обходит RLS).
    async fn svc(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Value {
        let key = self.service_key();
        let url = format!("{}{}", self.cfg.base(), path);
        let mut req = self
            .client
            .request(method, url)
            .header("apikey", &key)
            .header(reqwest::header::AUTHORIZATION, format!("Bearer {key}"))
            .header(reqwest::header::HeaderName::from_static("prefer"), "return=representation");
        if let Some(body) = body {
            req = req.json(&body);
        }
        let resp = req.send().await.expect("сеть недоступна — supabase запущен?");
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        assert!(status.is_success(), "{path} → {status}: {text}");
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }
}

async fn health(stack: &Stack) {
    let url = format!("{}/auth/v1/health", stack.cfg.base());
    let resp = stack.client.get(url).timeout(Duration::from_secs(3)).send().await;
    assert!(
        resp.map(|r| r.status().is_success()).unwrap_or(false),
        "локальный Supabase не отвечает — выполни `supabase start` в DB/supabase"
    );
}

/// Обеспечивает наличие тестового администратора и возвращает его сессию.
async fn ensure_admin(stack: &Stack) -> Session {
    let rest = RestClient::new(stack.cfg.clone(), stack.client.clone());
    let email = format!("desktop-live-{}@example.com", chrono::Utc::now().timestamp_micros());

    stack
        .svc(
            reqwest::Method::POST,
            "/auth/v1/admin/users",
            Some(json!({
                "email": email,
                "password": PASSWORD,
                "email_confirm": true,
                "app_metadata": { "role": "admin" },
                "user_metadata": { "full_name": "Live Тест" },
            })),
        )
        .await;

    let session = auth::sign_in(&stack.cfg, &stack.client, &rest, &email, PASSWORD)
        .await
        .expect("созданный тестовый пользователь должен входить");
    assert!(session.is_admin(), "тестовый пользователь не админ: {:?}", session.role);
    session
}

async fn verify_vision(stack: &Stack, backend: &Backend, session: &Session, cell_id: &str) {
    let attachment = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=300x240", "-frames:v", "1", "-f", "mjpeg", "pipe:1"])
        .output().expect("FFmpeg для тестового снимка");
    assert!(attachment.status.success());
    let path = format!("{}/staging/vision-live.jpg", session.user_id);
    stack.client.post(format!("{}/storage/v1/object/media/{path}", stack.cfg.base()))
        .header("apikey", &stack.cfg.supabase_anon_key).bearer_auth(&session.access_token)
        .header("Content-Type", "image/jpeg").body(attachment.stdout)
        .send().await.unwrap().error_for_status().expect("загрузить тестовый кадр");
    let rows = stack.svc(reqwest::Method::POST, "/rest/v1/incidents", Some(json!({
        "cell_id": cell_id, "reporter_id": session.user_id, "description": "Vision live test", "media_url": path,
    }))).await;
    let id = rows[0]["id"].as_str().unwrap();

    let deadline = Instant::now() + Duration::from_secs(330);
    let mut analysis = Value::Null;
    while Instant::now() < deadline {
        for response in backend.poll() {
            if let Response::VisionStatus { message, error } = response {
                if error { eprintln!("{message}"); }
            }
        }
        let rows = stack.svc(reqwest::Method::GET, &format!("/rest/v1/incidents?id=eq.{id}"), None).await;
        analysis = rows[0]["ai_analysis_json"].clone();
        if !analysis.is_null() { break; }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    stack.svc(reqwest::Method::DELETE, "/storage/v1/object/media", Some(json!({"prefixes": [path]}))).await;
    assert_eq!(analysis["status"], "complete", "{analysis}");
    assert_eq!(analysis["frames"], 1);
    eprintln!("Ollama → Supabase: {analysis}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "нужен запущенный локальный Supabase"]
async fn live_auth_rest_and_realtime() {
    let stack = Stack::new();
    health(&stack).await;

    let session = ensure_admin(&stack).await;
    assert!(!session.access_token.is_empty());

    // --- данные через REST (service-role, в обход RLS) --------------------
    let factory: Value = stack
        .svc(
            reqwest::Method::POST,
            "/rest/v1/factories",
            Some(json!({"name": "Live-тест", "address": "тестовая"})),
        )
        .await;
    let factory_id = factory[0]["id"].as_str().expect("factory id").to_string();

    let cell: Value = stack
        .svc(
            reqwest::Method::POST,
            "/rest/v1/cells",
            Some(json!({"factory_id": factory_id, "number": 4242})),
        )
        .await;
    let cell_id = cell[0]["id"].as_str().expect("cell id").to_string();

    let sensor: Value = stack
        .svc(
            reqwest::Method::POST,
            "/rest/v1/sensors",
            Some(json!({"cell_id": cell_id, "type": "temperature"})),
        )
        .await;
    let sensor_id = sensor[0]["id"].as_str().expect("sensor id").to_string();

    // --- REST-слой десктопа ---------------------------------------------
    let rest = RestClient::new(stack.cfg.clone(), stack.client.clone());
    let sensors = rest
        .list_sensors(&session.access_token)
        .await
        .expect("sensors (RLS: чтение всем авторизованным)");
    assert!(sensors.iter().any(|s| s.id == sensor_id));

    let incidents = rest.list_incidents(&session.access_token).await.expect("incidents");
    assert!(incidents.iter().all(|i| i.status.is_some()));

    // --- Realtime --------------------------------------------------------
    let (tx, rx) = mpsc::channel::<Response>();
    let task = realtime::spawn(stack.cfg.clone(), session.access_token.clone(), tx);

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut subscribed = false;
    while !subscribed && Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Response::RealtimeStatus(RealtimeStatus::Subscribed)) => subscribed = true,
            Ok(Response::RealtimeStatus(RealtimeStatus::Reconnecting(detail))) => {
                eprintln!("realtime: {detail}");
            }
            Ok(_) | Err(_) => {}
        }
    }
    assert!(subscribed, "подписка Realtime не установилась за 20 с");

    // вставка показания от service-role должна прийти подписчику
    stack
        .svc(
            reqwest::Method::POST,
            "/rest/v1/sensor_readings",
            Some(json!({"sensor_id": sensor_id, "value": 21.5})),
        )
        .await;

    let created = rest
        .create_incident(
            &session.access_token,
            &cell_id,
            "live-тест инцидента",
            "equipment_failure",
            Some(55.75),
            Some(37.62),
        )
        .await
        .expect("десктоп создаёт инцидент");
    assert_eq!(created.reporter_id.as_deref(), Some(session.user_id.as_str()));
    assert_eq!(created.status.as_deref(), Some("pending"));

    if std::env::var_os("T1_CHECK_WEB_LAB").is_some() {
        let output = std::process::Command::new("node")
            .current_dir("../WEB_LAB")
            .env("T1_TEST_ACCESS_TOKEN", &session.access_token)
            .env("T1_TEST_REFRESH_TOKEN", &session.refresh_token)
            .env("T1_TEST_USER", &session.user_id)
            .env("T1_TEST_CELL", &cell_id)
            .env("T1_TEST_INCIDENT", &created.id)
            .args(["--input-type=module", "-e", r#"
                import assert from 'node:assert/strict'
                import { createServer } from 'vite'
                const vite = await createServer({ server: { middlewareMode: true, ws: false }, appType: 'custom' })
                try {
                    const { supabase } = await vite.ssrLoadModule('/src/lib/supabase.ts')
                    const { createIncident, fetchRecentIncidents } = await vite.ssrLoadModule('/src/lib/api.ts')
                    const { error } = await supabase.auth.setSession({ access_token: process.env.T1_TEST_ACCESS_TOKEN, refresh_token: process.env.T1_TEST_REFRESH_TOKEN })
                    if (error) throw error
                    const rows = await fetchRecentIncidents(supabase, 100)
                    assert(rows.some(row => row.id === process.env.T1_TEST_INCIDENT))
                    const created = await createIncident(supabase, {
                        cell_id: process.env.T1_TEST_CELL, reporter_id: process.env.T1_TEST_USER,
                        description: 'Web Lab → Desktop integration',
                    })
                    console.log(created.id)
                    await supabase.auth.stopAutoRefresh()
                } finally {
                    await vite.close()
                }
            "#])
            .output().expect("Node.js для проверки Web Lab");
        assert!(output.status.success(), "Web Lab: {}", String::from_utf8_lossy(&output.stderr));
        let stdout = String::from_utf8(output.stdout).unwrap();
        let web_incident_id = stdout.lines().last().expect("ID веб-заявки");
        let rows = rest.list_incidents(&session.access_token).await.expect("список заявок на ПК");
        assert!(rows.iter().any(|row| row.id == web_incident_id));
        eprintln!("Web Lab ↔ Desktop: обе заявки видны");
    }

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut reading_seen = false;
    let mut incident_seen = false;
    while !(reading_seen && incident_seen) && Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Response::RealtimeChange(change)) => {
                eprintln!(
                    "change: table={} type={} record={:?}",
                    change.table, change.kind, change.record
                );
                let record = change.record.clone();
                match change.table.as_str() {
                    "sensor_readings" => {
                        reading_seen = true;
                        assert!(change.is_insert());
                        assert_eq!(record.expect("record")["sensor_id"], sensor_id);
                    }
                    "incidents" if record.as_ref().is_some_and(|row| row["id"] == created.id) => {
                        incident_seen = true;
                        assert_eq!(
                            record.expect("record")["description"],
                            "live-тест инцидента"
                        );
                    }
                    _ => {}
                }
            }
            Ok(Response::RealtimeStatus(status)) => {
                eprintln!("status: {status:?}");
            }
            Ok(other) => eprintln!("other: {other:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(err) => eprintln!("channel: {err}"),
        }
    }
    task.abort();

    assert!(reading_seen, "не пришло событие sensor_readings");
    assert!(incident_seen, "не пришло событие incidents");

    // --- Backend-мост (команды UI → фоновый рантайм) ---------------------
    let backend = Backend::spawn(stack.cfg.clone());
    backend.send(Command::LoadSensors {
        token: session.access_token.clone(),
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut loaded = false;
    while !loaded && Instant::now() < deadline {
        for response in backend.poll() {
            if let Response::Sensors(result) = response {
                let sensors = result.expect("команда LoadSensors");
                assert!(sensors.iter().any(|s| s.id == sensor_id));
                loaded = true;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(loaded, "Backend не вернул ответ на LoadSensors");
    backend.send(Command::StopRealtime);
    if std::env::var_os("T1_CHECK_VISION").is_some() {
        verify_vision(&stack, &backend, &session, &cell_id).await;
    }

    // --- уборка: каскадно удаляет ячейку, датчик и показания --------------
    stack
        .svc(
            reqwest::Method::DELETE,
            &format!("/rest/v1/factories?id=eq.{factory_id}"),
            None,
        )
        .await;
    stack.svc(reqwest::Method::DELETE, &format!("/auth/v1/admin/users/{}", session.user_id), None).await;
}
