//! API-слой: REST (PostgREST/GoTrue), авторизация и Realtime.
//!
//! Все сетевые операции выполняются в фоновом tokio-рантайме: UI шлёт
//! [`Command`] через канал, рантайм возвращает [`Response`] тем же способом.

pub mod auth;
#[cfg(test)]
mod live_tests;
pub mod models;
pub mod realtime;
pub mod rest;
mod vision;

use std::time::Duration;

use serde_json::Value;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::config::Config;
use crate::error::Result;

use models::{DbChange, Incident, Profile, Sensor, SensorReading, Session, Cell};
use rest::RestClient;

/// Команда из UI в фоновый рантайм.
#[derive(Debug, Clone)]
pub enum Command {
    /// Вход по email/паролю.
    SignIn { email: String, password: String },
    /// Обновление access-token по refresh-token.
    Refresh { refresh_token: String },

    LoadProfiles { token: String },
    UpdateProfile {
        token: String,
        id: String,
        full_name: Option<String>,
        role: Option<String>,
    },
    CreateProfile {
        email: String,
        password: String,
        full_name: String,
        role: String,
    },
    DeleteProfile { id: String },

    LoadCells { token: String },
    LoadSensors { token: String },
    LoadIncidents { token: String },
    LoadReadings {
        token: String,
        sensor_id: Option<String>,
        limit: i64,
    },
    UpdateIncident {
        token: String,
        id: String,
        patch: Value,
    },
    CreateIncident {
        token: String,
        cell_id: String,
        description: String,
        incident_type: String,
        latitude: Option<f64>,
        longitude: Option<f64>,
    },
    LoadTable {
        token: String,
        table: String,
        limit: i64,
    },

    /// Запуск Realtime-подписки (останавливает предыдущую).
    StartRealtime { token: String },
    /// Перезапуск подписки с новым access-token (после refresh).
    UpdateRealtimeToken { token: String },
    StopRealtime,
}

/// Ответ фонового рантайма в UI.
#[derive(Debug)]
pub enum Response {
    SignedIn(Result<Session>),
    Refreshed(Result<Session>),

    Profiles(Result<Vec<Profile>>),
    ProfileSaved(Result<Profile>),
    ProfileCreated(Result<String>),
    ProfileDeleted(Result<()>),

    Cells(Result<Vec<Cell>>),
    Sensors(Result<Vec<Sensor>>),
    Incidents(Result<Vec<Incident>>),
    Readings {
        sensor_id: Option<String>,
        rows: Result<Vec<SensorReading>>,
    },
    IncidentUpdated(Result<Incident>),
    IncidentCreated(Result<Incident>),
    TableRows {
        table: String,
        rows: Result<Vec<Value>>,
    },

    RealtimeStatus(RealtimeStatus),
    RealtimeChange(DbChange),
    VisionStatus { message: String, error: bool },
}

/// Состояние WebSocket-подписки на Realtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RealtimeStatus {
    Stopped,
    Connecting,
    Subscribed,
    Reconnecting(String),
}

impl RealtimeStatus {
    pub fn label(&self) -> &str {
        match self {
            RealtimeStatus::Stopped => "Realtime: отключено",
            RealtimeStatus::Connecting => "Realtime: подключение…",
            RealtimeStatus::Subscribed => "Realtime: подключено",
            RealtimeStatus::Reconnecting(_) => "Realtime: переподключение…",
        }
    }
}

/// Мост между UI (синхронный) и tokio-рантаймом (асинхронный).
pub struct Backend {
    tx: UnboundedSender<Command>,
    rx: std::sync::mpsc::Receiver<Response>,
    cfg: Config,
}

impl Backend {
    pub fn spawn(cfg: Config) -> Self {
        let (tx, cmd_rx) = unbounded_channel::<Command>();
        let (res_tx, res_rx) = std::sync::mpsc::channel::<Response>();
        let thread_cfg = cfg.clone();

        std::thread::Builder::new()
            .name("supabase-runtime".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("не удалось создать tokio-рантайм");
                rt.block_on(runtime_loop(thread_cfg, cmd_rx, res_tx));
            })
            .expect("не удалось запустить поток рантайма");

        Self {
            tx,
            rx: res_rx,
            cfg,
        }
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Поставить команду в очередь (не блокирующе).
    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }

    /// Забрать все готовые ответы.
    pub fn poll(&self) -> Vec<Response> {
        self.rx.try_iter().collect()
    }
}

async fn runtime_loop(
    cfg: Config,
    mut cmd_rx: UnboundedReceiver<Command>,
    res_tx: std::sync::mpsc::Sender<Response>,
) {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default();
    let rest = RestClient::new(cfg.clone(), client.clone());
    let _vision = vision::start(&cfg, &client, &res_tx);
    let mut realtime: Option<realtime::RealtimeTask> = None;

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            Command::StartRealtime { token } | Command::UpdateRealtimeToken { token } => {
                if let Some(task) = realtime.take() {
                    task.abort();
                }
                realtime = Some(realtime::spawn(cfg.clone(), token, res_tx.clone()));
            }
            Command::StopRealtime => {
                if let Some(task) = realtime.take() {
                    task.abort();
                }
                let _ = res_tx.send(Response::RealtimeStatus(RealtimeStatus::Stopped));
            }

            Command::SignIn { email, password } => {
                let cfg = cfg.clone();
                let client = client.clone();
                let rest = rest.clone();
                spawn(&res_tx, Response::SignedIn, async move {
                    auth::sign_in(&cfg, &client, &rest, &email, &password).await
                });
            }
            Command::Refresh { refresh_token } => {
                let cfg = cfg.clone();
                let client = client.clone();
                spawn(&res_tx, Response::Refreshed, async move {
                    auth::refresh(&cfg, &client, &refresh_token).await
                });
            }

            Command::LoadProfiles { token } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::Profiles, async move {
                    rest.list_profiles(&token).await
                });
            }
            Command::UpdateProfile {
                token,
                id,
                full_name,
                role,
            } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::ProfileSaved, async move {
                    rest.update_profile(&token, &id, full_name.as_deref(), role.as_deref())
                        .await
                });
            }
            Command::CreateProfile {
                email,
                password,
                full_name,
                role,
            } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::ProfileCreated, async move {
                    rest.create_user(&email, &password, &full_name, &role).await
                });
            }
            Command::DeleteProfile { id } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::ProfileDeleted, async move {
                    rest.delete_user(&id).await
                });
            }

            Command::LoadCells { token } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::Cells, async move {
                    rest.list_cells(&token).await
                });
            }
            Command::LoadSensors { token } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::Sensors, async move {
                    rest.list_sensors(&token).await
                });
            }
            Command::LoadIncidents { token } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::Incidents, async move {
                    rest.list_incidents(&token).await
                });
            }
            Command::LoadReadings {
                token,
                sensor_id,
                limit,
            } => {
                let rest = rest.clone();
                let tx = res_tx.clone();
                let key = sensor_id.clone();
                tokio::spawn(async move {
                    let rows = rest.list_readings(&token, sensor_id.as_deref(), limit).await;
                    let _ = tx.send(Response::Readings {
                        sensor_id: key,
                        rows,
                    });
                });
            }
            Command::UpdateIncident { token, id, patch } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::IncidentUpdated, async move {
                    rest.update_incident(&token, &id, &patch).await
                });
            }
            Command::CreateIncident {
                token,
                cell_id,
                description,
                incident_type,
                latitude,
                longitude,
            } => {
                let rest = rest.clone();
                spawn(&res_tx, Response::IncidentCreated, async move {
                    rest.create_incident(
                        &token,
                        &cell_id,
                        &description,
                        &incident_type,
                        latitude,
                        longitude,
                    )
                    .await
                });
            }
            Command::LoadTable { token, table, limit } => {
                let rest = rest.clone();
                let tx = res_tx.clone();
                tokio::spawn(async move {
                    let rows = rest.table_rows(&token, &table, limit).await;
                    let _ = tx.send(Response::TableRows { table, rows });
                });
            }
        }
    }

    if let Some(task) = realtime.take() {
        task.abort();
    }
}

/// Запускает future и кладёт его результат в канал как `Response`.
fn spawn<T, F>(tx: &std::sync::mpsc::Sender<Response>, wrap: fn(Result<T>) -> Response, fut: F)
where
    T: Send + 'static,
    F: std::future::Future<Output = Result<T>> + Send + 'static,
{
    let tx = tx.clone();
    tokio::spawn(async move {
        let _ = tx.send(wrap(fut.await));
    });
}
