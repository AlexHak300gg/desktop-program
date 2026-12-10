//! GUI десктопного приложения (eframe/egui): оболочка, навигация,
//! журнал событий и разбор ответов фонового API-слоя.

pub mod db_viewer;
pub mod employees;
pub mod incident_create;
pub mod incident_review;
pub mod login;
pub mod present;
pub mod sensors;
pub mod settings;
pub mod theme;
pub mod widgets;

use chrono::{DateTime, Utc};
use eframe::egui;

use crate::api::models::{
    short_id, Cell, DbChange, Incident, Profile, Sensor, SensorReading, Session,
};
use crate::api::{Backend, Command, RealtimeStatus, Response};

use theme::{medium, palette, semibold, ThemeMode};
use widgets::{text, Icon};

/// Экраны приложения (пункты сайдбара из макета).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Incidents,
    CreateIncident,
    Employees,
    Sensors,
    DbViewer,
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 6] = [
        Screen::Incidents,
        Screen::CreateIncident,
        Screen::Employees,
        Screen::Sensors,
        Screen::DbViewer,
        Screen::Settings,
    ];

    pub fn title(&self) -> &'static str {
        match self {
            Screen::Incidents => "Инциденты",
            Screen::CreateIncident => "Создать инцидент",
            Screen::Employees => "Сотрудники",
            Screen::Sensors => "Датчики",
            Screen::DbViewer => "База данных",
            Screen::Settings => "Настройки",
        }
    }

    pub fn icon(&self) -> Icon {
        match self {
            Screen::Incidents => Icon::Alert,
            Screen::CreateIncident => Icon::Image,
            Screen::Employees => Icon::Users,
            Screen::Sensors => Icon::Radio,
            Screen::DbViewer => Icon::Database,
            Screen::Settings => Icon::Settings,
        }
    }

    /// Экран «Сотрудники» доступен только администратору (ТЗ, Этап 3).
    pub fn admin_only(&self) -> bool {
        matches!(self, Screen::Employees)
    }

    /// Экран создания инцидента доступен операторам и админам (не только просмотр).
    pub fn incident_create_allowed(&self) -> bool {
        matches!(self, Screen::CreateIncident)
    }
}

/// Уровень записи журнала.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Error,
}

/// Запись журнала событий внизу окна.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub time: DateTime<Utc>,
    pub level: Level,
    pub text: String,
}

impl LogEntry {
    fn new(level: Level, text: impl Into<String>) -> Self {
        Self {
            time: Utc::now(),
            level,
            text: text.into(),
        }
    }
}

/// Общие данные, разделяемые экранами (читаются экранами, пишет [`App::pump`]).
pub struct AppData<'a> {
    pub cells: &'a [Cell],
    pub profiles: &'a [Profile],
    pub sensors: &'a [Sensor],
    pub incidents: &'a [Incident],
    /// История показаний по датчикам: `sensor_id → ряд (по возрастанию времени)`.
    pub readings: &'a std::collections::HashMap<String, Vec<SensorReading>>,
    /// Датчики, у которых история уже загружена с сервера.
    pub readings_loaded: &'a std::collections::HashSet<String>,
    pub realtime: &'a RealtimeStatus,
}

/// Контекст экрана: куда слать команды и что читать.
pub struct ScreenCtx<'a> {
    pub backend: &'a Backend,
    pub session: &'a Session,
    pub data: AppData<'a>,
}

impl ScreenCtx<'_> {
    pub fn token(&self) -> String {
        self.session.access_token.clone()
    }
}

/// Корневое состояние приложения.
pub struct App {
    backend: Backend,
    session: Option<Session>,
    screen: Screen,
    startup_error: Option<String>,

    // общие данные
    cells: Vec<Cell>,
    profiles: Vec<Profile>,
    sensors: Vec<Sensor>,
    incidents: Vec<Incident>,
    readings: std::collections::HashMap<String, Vec<SensorReading>>,
    readings_loaded: std::collections::HashSet<String>,
    realtime: RealtimeStatus,

    // экраны
    login: login::LoginState,
    employees: employees::EmployeesState,
    sensors_ui: sensors::SensorsState,
    incidents_ui: incident_review::IncidentsState,
    incident_create_ui: incident_create::IncidentCreateState,
    db_ui: db_viewer::DbState,
    settings_ui: settings::SettingsState,
    theme_mode: ThemeMode,

    log: Vec<LogEntry>,
    refresh_in_flight: bool,
    next_repair_queue_refresh: std::time::Instant,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        backend: Backend,
        startup_error: Option<String>,
    ) -> Self {
        theme::install(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let theme_mode = cc
            .storage
            .and_then(|s| s.get_string(THEME_KEY))
            .map(|k| ThemeMode::from_key(&k))
            .unwrap_or(ThemeMode::System);
        theme_mode.apply(&cc.egui_ctx);
        let mut app = Self {
            backend,
            session: None,
            screen: Screen::Incidents,
            startup_error,
            cells: Vec::new(),
            profiles: Vec::new(),
            sensors: Vec::new(),
            incidents: Vec::new(),
            readings: std::collections::HashMap::new(),
            readings_loaded: std::collections::HashSet::new(),
            realtime: RealtimeStatus::Stopped,
            login: login::LoginState::default(),
            employees: employees::EmployeesState::default(),
            sensors_ui: sensors::SensorsState::default(),
            incidents_ui: incident_review::IncidentsState::default(),
            incident_create_ui: incident_create::IncidentCreateState::default(),
            db_ui: db_viewer::DbState::default(),
            settings_ui: settings::SettingsState::default(),
            theme_mode,
            log: Vec::new(),
            refresh_in_flight: false,
            next_repair_queue_refresh: std::time::Instant::now(),
        };
        if let Some(err) = app.startup_error.clone() {
            app.log.push(LogEntry::new(Level::Error, err));
        }
        app.log.push(LogEntry::new(
            Level::Info,
            format!("Подключение: {}", app.backend.config().base()),
        ));
        app
    }

    fn info(&mut self, text: impl Into<String>) {
        self.log.push(LogEntry::new(Level::Info, text));
    }

    fn error(&mut self, text: impl Into<String>) {
        self.log.push(LogEntry::new(Level::Error, text));
    }

    /// Разбор всех ответов фонового рантайма.
    fn pump(&mut self, ctx: &egui::Context) {
        let responses = self.backend.poll();
        if responses.is_empty() {
            return;
        }
        for response in responses {
            self.handle(response);
        }
        ctx.request_repaint();
    }

    fn handle(&mut self, response: Response) {
        match response {
            Response::SignedIn(Ok(session)) => {
                self.info(format!(
                    "Вход выполнен: {} (роль: {})",
                    session.display_name(),
                    session.role.as_deref().unwrap_or("—")
                ));
                self.session = Some(session);
                self.screen = Screen::Incidents;
                self.load_all();
                if let Some(token) = self.session.as_ref().map(|s| s.access_token.clone()) {
                    self.backend.send(Command::StartRealtime { token });
                }
            }
            Response::SignedIn(Err(err)) => {
                self.error(format!("Вход: {}", err.short()));
                self.login.busy = false;
                self.login.error = Some(err.short());
            }

            Response::Refreshed(Ok(mut fresh)) => {
                if let Some(prev) = self.session.replace(fresh.clone()) {
                    fresh.full_name = prev.full_name;
                    fresh.role = prev.role;
                    self.session = Some(fresh);
                }
                self.refresh_in_flight = false;
                if let Some(token) = self.session.as_ref().map(|s| s.access_token.clone()) {
                    self.backend.send(Command::UpdateRealtimeToken { token });
                }
            }
            Response::Refreshed(Err(err)) => {
                self.refresh_in_flight = false;
                self.error(format!("Сессия истекла: {}", err.short()));
                self.sign_out();
            }

            Response::Profiles(result) => {
                self.employees.loading = false;
                match result {
                    Ok(profiles) => {
                        self.info(format!("Сотрудников загружено: {}", profiles.len()));
                        self.profiles = profiles;
                    }
                    Err(err) => self.error(format!("Сотрудники: {}", err.short())),
                }
            }
            Response::ProfileSaved(result) => {
                self.employees.busy = false;
                match result {
                    Ok(profile) => {
                        self.info(format!("Профиль обновлён: {}", profile.full_name.clone().unwrap_or_else(|| short_id(&profile.id))));
                        upsert_profile(&mut self.profiles, profile);
                    }
                    Err(err) => self.error(format!("Сохранение профиля: {}", err.short())),
                }
            }
            Response::ProfileCreated(result) => {
                self.employees.busy = false;
                match result {
                    Ok(id) => {
                        self.info(format!("Сотрудник создан: {}", short_id(&id)));
                        self.backend.send(Command::LoadProfiles {
                            token: self.token(),
                        });
                        self.employees.clear_create_form();
                    }
                    Err(err) => self.error(format!("Создание сотрудника: {}", err.short())),
                }
            }
            Response::ProfileDeleted(result) => {
                self.employees.busy = false;
                match result {
                    Ok(()) => {
                        self.info("Учётная запись удалена");
                        self.backend.send(Command::LoadProfiles {
                            token: self.token(),
                        });
                    }
                    Err(err) => self.error(format!("Удаление сотрудника: {}", err.short())),
                }
            }

            Response::Cells(result) => {
                self.sensors_ui.loading = false;
                match result {
                    Ok(cells) => self.cells = cells,
                    Err(err) => self.error(format!("Ячейки: {}", err.short())),
                }
            }
            Response::Sensors(result) => {
                self.sensors_ui.loading = false;
                match result {
                    Ok(sensors) => {
                        self.info(format!("Датчиков загружено: {}", sensors.len()));
                        self.sensors = sensors;
                        self.sensors_ui.autoselect(&self.sensors);
                    }
                    Err(err) => self.error(format!("Датчики: {}", err.short())),
                }
            }
            Response::Incidents(result) => {
                self.incidents_ui.loading = false;
                match result {
                    Ok(incidents) => {
                        self.info(format!("Инцидентов загружено: {}", incidents.len()));
                        self.incidents = incidents;
                    }
                    Err(err) => self.error(format!("Инциденты: {}", err.short())),
                }
            }
            Response::Readings { sensor_id, rows } => {
                self.sensors_ui.loading = false;
                match rows {
                    Ok(mut readings) => {
                        readings.sort_by_key(|r| r.timestamp);
                        if let Some(id) = &sensor_id {
                            self.readings_loaded.insert(id.clone());
                        }
                        let key = sensor_id.unwrap_or_default();
                        self.readings.insert(key, readings);
                    }
                    Err(err) => self.error(format!("Показания: {}", err.short())),
                }
            }
            Response::IncidentUpdated(result) => {
                self.incidents_ui.busy = false;
                self.employees.busy = false;
                match result {
                    Ok(incident) => {
                        self.info(format!(
                            "Инцидент {} → {}{}",
                            short_id(&incident.id),
                            incident.status.as_deref().unwrap_or("?"),
                            incident
                                .assigned_to
                                .as_ref()
                                .map(|a| format!(", исполнитель {}", short_id(a)))
                                .unwrap_or_default()
                        ));
                        upsert_incident(&mut self.incidents, incident);
                    }
                    Err(err) => self.error(format!("Обновление инцидента: {}", err.short())),
                }
            }
            Response::IncidentCreated(result) => {
                if !self.incident_create_ui.busy {
                    return;
                }
                self.incident_create_ui.busy = false;
                match result {
                    Ok(incident) => {
                        self.info(format!(
                            "Инцидент создан: {} (ячейка {})",
                            short_id(&incident.id),
                            short_id(&incident.cell_id)
                        ));
                        upsert_incident(&mut self.incidents, incident);
                        self.incident_create_ui = Default::default();
                        if self.screen == Screen::CreateIncident {
                            self.screen = Screen::Incidents;
                        }
                    }
                    Err(err) => {
                        let message = format!("Создание инцидента: {}", err.short());
                        self.incident_create_ui.error = Some(message.clone());
                        self.error(message);
                    }
                }
            }
            Response::TableRows { table, rows } => {
                self.db_ui.loading = false;
                match rows {
                    Ok(rows) => {
                        self.info(format!("{}: строк {}", table, rows.len()));
                        self.db_ui.set_rows(table, rows);
                    }
                    Err(err) => {
                        self.db_ui.error = Some(err.short());
                        self.error(format!("Таблица {table}: {}", err.short()));
                    }
                }
            }

            Response::RealtimeStatus(status) => {
                let previous = self.realtime.clone();
                self.realtime = status;
                if previous != self.realtime {
                    self.info(self.realtime.label().to_string());
                    if self.realtime == RealtimeStatus::Subscribed {
                        if let Some(session) = &self.session {
                            self.backend.send(Command::LoadIncidents { token: session.access_token.clone() });
                        }
                    }
                }
            }
            Response::RealtimeChange(change) => self.apply_change(change),
            Response::VisionStatus { message, error } => {
                if error {
                    self.error(message);
                } else {
                    self.info(message);
                }
            }
        }
    }

    /// Событие Realtime → обновление локальных копий данных.
    fn apply_change(&mut self, change: DbChange) {
        match change.table.as_str() {
            "sensor_readings" if change.is_insert() => {
                if let Some(record) = change.record {
                    if let Ok(reading) = serde_json::from_value::<SensorReading>(record) {
                        let series = self
                            .readings
                            .entry(reading.sensor_id.clone())
                            .or_default();
                        series.push(reading);
                        if series.len() > 2000 {
                            let drop = series.len() - 2000;
                            series.drain(0..drop);
                        }
                    }
                }
            }
            "incidents" => {
                if change.is_delete() {
                    if let Some(old) = change.old_record.and_then(|v| v["id"].as_str().map(str::to_string)) {
                        self.incidents.retain(|i| i.id != old);
                    }
                } else if let Some(record) = change.record {
                    if let Ok(incident) = serde_json::from_value::<Incident>(record) {
                        upsert_incident(&mut self.incidents, incident);
                    }
                }
            }
            "notifications" => {
                let title = change
                    .record
                    .as_ref()
                    .and_then(|r| r["title"].as_str())
                    .unwrap_or("уведомление");
                self.info(format!("Уведомление: {title}"));
            }
            _ => {}
        }
    }

    fn token(&self) -> String {
        self.session
            .as_ref()
            .map(|s| s.access_token.clone())
            .unwrap_or_default()
    }

    /// Первоначальная загрузка данных после входа.
    fn load_all(&mut self) {
        let token = self.token();
        self.employees.loading = true;
        self.sensors_ui.loading = true;
        self.incidents_ui.loading = true;
        self.backend.send(Command::LoadProfiles { token: token.clone() });
        self.backend.send(Command::LoadCells { token: token.clone() });
        self.backend.send(Command::LoadSensors { token: token.clone() });
        self.backend.send(Command::LoadIncidents { token });
    }

    fn sign_out(&mut self) {
        self.backend.send(Command::StopRealtime);
        self.session = None;
        self.login = login::LoginState::default();
        self.realtime = RealtimeStatus::Stopped;
        self.cells.clear();
        self.profiles.clear();
        self.sensors.clear();
        self.incidents.clear();
        self.incident_create_ui = Default::default();
        self.readings.clear();
        self.readings_loaded.clear();
        self.info("Выход из системы");
    }

    /// Периодическое обновление access-token.
    fn refresh_if_needed(&mut self) {
        if self.refresh_in_flight {
            return;
        }
        let expired = match &self.session {
            Some(session) => session.expires_soon(),
            None => return,
        };
        if expired {
            self.refresh_in_flight = true;
            if let Some(session) = &self.session {
                let refresh_token = session.refresh_token.clone();
                self.backend.send(Command::Refresh { refresh_token });
                self.info("Обновление access-token…");
            }
        }
    }
}

const THEME_KEY: &str = "theme_mode";

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(THEME_KEY, self.theme_mode.key().to_string());
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump(ctx);
        self.refresh_if_needed();

        match &self.session {
            Some(_) => self.shell(ctx),
            None => self.login_screen(ctx),
        }

        // покадровая перерисовка, пока есть активные запросы / живой Realtime
        let busy = self.employees.loading
            || self.sensors_ui.loading
            || self.incidents_ui.loading
            || self.db_ui.loading
            || self.employees.busy
            || self.incidents_ui.busy
            || self.refresh_in_flight
            || self.login.busy
            || self.realtime == RealtimeStatus::Connecting
            || matches!(self.realtime, RealtimeStatus::Reconnecting(_));
        let repairman = self.session.as_ref().filter(|s| s.role.as_deref() == Some("operator"));
        if let Some(session) = repairman {
            let now = std::time::Instant::now();
            if now >= self.next_repair_queue_refresh {
                self.backend.send(Command::LoadIncidents { token: session.access_token.clone() });
                self.next_repair_queue_refresh = now + std::time::Duration::from_secs(10);
            }
            ctx.request_repaint_after(self.next_repair_queue_refresh.saturating_duration_since(now));
        }
        if busy || self.incident_create_ui.busy || self.realtime == RealtimeStatus::Subscribed {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }
}

impl App {
    fn login_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let mut submitted = false;
            self.login.ui(
                ui,
                &self.startup_error,
                &self.backend.config().supabase_url,
                &mut submitted,
            );
            if submitted && self.startup_error.is_none() && !self.login.busy {
                self.login.busy = true;
                self.login.error = None;
                self.backend.send(Command::SignIn {
                    email: self.login.email.trim().to_string(),
                    password: self.login.password.clone(),
                });
            }
        });
    }

    /// Сайдбар из макета и активный экран.
    fn shell(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let p = palette(ctx);

        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(240.0)
            .frame(
                egui::Frame::none()
                    .fill(p.surface)
                    .stroke(egui::Stroke::new(1.0f32, p.border))
                    .inner_margin(egui::Margin { left: 16.0, right: 16.0, top: 24.0, bottom: 20.0 }),
            )
            .show(ctx, |ui| self.sidebar(ui, &session));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.background))
            .show(ctx, |ui| {
                let mut screen_ctx = ScreenCtx {
                    backend: &self.backend,
                    session: &session,
                    data: AppData {
                        cells: &self.cells,
                        profiles: &self.profiles,
                        sensors: &self.sensors,
                        incidents: &self.incidents,
                        readings: &self.readings,
                        readings_loaded: &self.readings_loaded,
                        realtime: &self.realtime,
                    },
                };
                match self.screen {
                    Screen::Incidents => self.incidents_ui.ui(ui, &mut screen_ctx),
                    Screen::CreateIncident => {
                        if self.incident_create_ui.ui(ui, &mut screen_ctx) {
                            self.screen = Screen::Incidents;
                        }
                    }
                    Screen::Employees => self.employees.ui(ui, &mut screen_ctx),
                    Screen::Sensors => self.sensors_ui.ui(ui, &mut screen_ctx),
                    Screen::DbViewer => self.db_ui.ui(ui, &mut screen_ctx),
                    Screen::Settings => {
                        let action = self.settings_ui.ui(ui, &mut screen_ctx, &mut self.theme_mode, &mut self.log);
                        if action.theme_changed {
                            self.theme_mode.apply(ui.ctx());
                        }
                        if action.sign_out {
                            self.sign_out();
                        }
                    }
                }
            });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, session: &Session) {
        let p = palette(ui.ctx());

        // Бренд
        egui::Frame::none()
            .inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 0.0, bottom: 20.0 })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    widgets::logo(ui, 36.0);
                    ui.label(text("ФиксПро", 20.0, semibold(), p.text));
                });
            });

        // Пункты
        ui.spacing_mut().item_spacing.y = 4.0;
        let admin = session.is_admin();
        let is_operator = session.role.as_deref() == Some("inspector") || admin;
        for screen in Screen::ALL {
            if screen.admin_only() && !admin {
                continue;
            }
            if screen.incident_create_allowed() && !is_operator {
                continue;
            }
            let active = self.screen == screen;
            if nav_item(ui, screen.icon(), screen.title(), active).clicked() {
                self.screen = screen;
            }
        }

        // Пользователь — внизу
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            widgets::muted(p, 12.0)
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        widgets::avatar(ui, session.display_name(), 36.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(egui::Label::new(text(session.display_name(), 14.0, medium(), p.text)).truncate());
                            let role = session.role.as_deref().map(role_label).unwrap_or("Сотрудник");
                            ui.label(text(role, 12.0, egui::FontFamily::Proportional, p.text_secondary));
                        });
                    });
                });
        });
    }
}

/// Пункт сайдбара: 40 px, скругление 8, активный — голубая плашка.
fn nav_item(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool) -> egui::Response {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
    let bg = if active {
        p.primary_container
    } else if response.hovered() {
        p.surface_muted
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, egui::Rounding::same(8.0), bg);
    let color = if active { p.link } else { p.text_secondary };
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(12.0, 10.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 12.0;
    widgets::icon(&mut child, icon, 20.0, color);
    let family = if active { medium() } else { egui::FontFamily::Proportional };
    child.label(text(label, 14.0, family, color));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn upsert_profile(profiles: &mut Vec<Profile>, profile: Profile) {
    match profiles.iter_mut().find(|p| p.id == profile.id) {
        Some(slot) => *slot = profile,
        None => profiles.insert(0, profile),
    }
}

fn upsert_incident(incidents: &mut Vec<Incident>, incident: Incident) {
    match incidents.iter_mut().find(|i| i.id == incident.id) {
        Some(slot) => *slot = incident,
        None => incidents.insert(0, incident),
    }
}

/// Русское название роли.
pub fn role_label(role: &str) -> &'static str {
    match role {
        "admin" => "Администратор",
        "operator" => "Ремонтник",
        "inspector" => "Оператор",
        _ => "Сотрудник",
    }
}

/// Цвет статуса (инциденты, ячейки, датчики).
pub fn status_color(status: &str) -> egui::Color32 {
    match status {
        "pending" | "maintenance" => egui::Color32::from_rgb(230, 180, 60),
        "accepted" => egui::Color32::from_rgb(90, 160, 240),
        "resolved" | "active" | "online" => egui::Color32::from_rgb(110, 190, 120),
        "inactive" | "offline" => egui::Color32::from_rgb(140, 140, 140),
        "error" => egui::Color32::from_rgb(230, 90, 90),
        _ => egui::Color32::LIGHT_GRAY,
    }
}

/// Цвет и текст индикатора Realtime.
pub fn realtime_badge(status: &RealtimeStatus) -> (egui::Color32, String) {
    match status {
        RealtimeStatus::Stopped => (
            egui::Color32::from_rgb(150, 150, 150),
            "Realtime: отключено".into(),
        ),
        RealtimeStatus::Connecting => (
            egui::Color32::from_rgb(230, 180, 60),
            "Realtime: подключение…".into(),
        ),
        RealtimeStatus::Subscribed => (
            egui::Color32::from_rgb(110, 190, 120),
            "Realtime: подключено".into(),
        ),
        RealtimeStatus::Reconnecting(detail) => (
            egui::Color32::from_rgb(230, 120, 90),
            detail.clone(),
        ),
    }
}
