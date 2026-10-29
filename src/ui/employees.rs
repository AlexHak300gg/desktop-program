//! Раздел «Сотрудники» (макет D2): таблица, регистрация и изменение профилей,
//! назначение задач. По ТЗ — только для admin.

use std::collections::HashMap;

use eframe::egui::{self, vec2, FontFamily, Margin, Rounding, Stroke};

use crate::api::models::{short_id, Incident, Profile};
use crate::api::rest::RestClient;
use crate::api::Command;

use super::present;
use super::theme::{medium, palette, semibold};
use super::widgets::{self, text, ButtonKind, Tone};
use super::{role_label, ScreenCtx};

const ROLES: [&str; 3] = ["admin", "operator", "inspector"];

/// Ширины колонок таблицы из макета: ФИО (растягивается), Роль, Зона, Статус, Задач, действие.
const COLS: [f32; 6] = [200.0, 120.0, 90.0, 96.0, 50.0, 118.0];
const COL_GAP: f32 = 16.0;
const ROW_PAD: f32 = 20.0;

/// Ширины колонок под доступную ширину таблицы: лишнее/недостающее уходит в колонку ФИО.
fn col_widths(table_width: f32) -> [f32; 6] {
    let fixed: f32 = COLS[1..].iter().sum::<f32>() + COL_GAP * 5.0 + ROW_PAD * 2.0;
    let mut cols = COLS;
    cols[0] = (table_width - fixed).max(140.0);
    cols
}

#[derive(Default)]
pub struct EmployeesState {
    pub loading: bool,
    pub busy: bool,
    pub selected: Option<String>,
    pub show_create: bool,
    pub confirm_delete: bool,
    /// Сотрудник, для которого открыт выбор задачи («Назначить»).
    assign_for: Option<String>,

    new_email: String,
    new_password: String,
    new_name: String,
    new_role: String,

    edit_name: String,
    edit_role: String,
}

impl EmployeesState {
    pub fn clear_create_form(&mut self) {
        self.new_email.clear();
        self.new_password.clear();
        self.new_name.clear();
        self.new_role = "inspector".to_string();
        self.show_create = false;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        let p = palette(ui.ctx());
        let has_service_key = ctx.backend.config().has_service_role();
        let total = ctx.data.profiles.len();
        let count = format!("{total} {}", people_word(total));

        let mut open_create = false;
        widgets::page_header(
            ui,
            "Сотрудники",
            |ui| {
                widgets::meta_row(ui, &["Реестр работников системы", &count], 14.0, FontFamily::Proportional, p.text_secondary);
            },
            |ui| {
                if widgets::button(ui, "+ Добавить сотрудника", ButtonKind::Primary, false, has_service_key && !self.busy)
                    .on_disabled_hover_text("Нужен SUPABASE_SERVICE_ROLE_KEY в .env")
                    .clicked()
                {
                    open_create = true;
                }
                if self.loading {
                    ui.spinner();
                }
            },
        );
        if open_create {
            self.show_create = true;
            self.selected = None;
            self.confirm_delete = false;
        }

        egui::Frame::none()
            .inner_margin(Margin { left: 32.0, right: 32.0, top: 8.0, bottom: 32.0 })
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    let table_width = (ui.available_width() - 360.0 - 24.0).max(600.0);
                    ui.allocate_ui_with_layout(
                        vec2(table_width, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.table(ui, ctx),
                    );
                    ui.allocate_ui_with_layout(
                        vec2(360.0, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            widgets::card(p).show(ui, |ui| {
                                ui.set_width(360.0 - 48.0);
                                ui.spacing_mut().item_spacing.y = 8.0;
                                if self.selected.is_some() && !self.show_create {
                                    self.edit_form(ui, ctx, has_service_key);
                                } else {
                                    self.create_form(ui, ctx, has_service_key);
                                }
                            });
                        },
                    );
                });
            });

        self.assign_window(ui.ctx(), ctx);
    }

    /// Таблица сотрудников в карточке со скруглением 12.
    fn table(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        let p = palette(ui.ctx());
        let labels = present::cell_labels(ctx.data.cells);
        let tasks = active_tasks(ctx.data.incidents);

        egui::Frame::none()
            .fill(p.surface)
            .stroke(Stroke::new(1.0f32, p.border))
            .rounding(Rounding::same(12.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let cols = col_widths(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(COL_GAP, 0.0);

                // Шапка
                egui::Frame::none()
                    .fill(p.surface_muted)
                    .rounding(Rounding { nw: 12.0, ne: 12.0, sw: 0.0, se: 0.0 })
                    .inner_margin(Margin::symmetric(ROW_PAD, 10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::row(ui, 16.0, |ui| {
                            for (title, w) in ["ФИО", "Роль", "Зона", "Статус", "Задач", ""].iter().zip(cols) {
                                cell(ui, w, 16.0, |ui| {
                                    ui.label(text(*title, 12.0, medium(), p.text_secondary));
                                });
                            }
                        });
                    });

                if self.loading && ctx.data.profiles.is_empty() {
                    widgets::empty_state(ui, "Загрузка списка…", true);
                    return;
                }
                if ctx.data.profiles.is_empty() {
                    widgets::empty_state(
                        ui,
                        "Нет данных: список зависит от RLS — админ видит всех, остальные только себя",
                        false,
                    );
                    return;
                }

                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    let last = ctx.data.profiles.len() - 1;
                    for (index, profile) in ctx.data.profiles.iter().enumerate() {
                        let selected = self.selected.as_deref() == Some(profile.id.as_str());
                        let my_tasks: &[&Incident] = tasks.get(profile.id.as_str()).map(Vec::as_slice).unwrap_or(&[]);
                        let row = egui::Frame::none()
                            .fill(if selected { p.primary_container } else { egui::Color32::TRANSPARENT })
                            .inner_margin(Margin::symmetric(ROW_PAD, 12.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                widgets::row(ui, 44.0, |ui| {
                                    let name = profile
                                        .full_name
                                        .clone()
                                        .filter(|n| !n.trim().is_empty())
                                        .unwrap_or_else(|| short_id(&profile.id));
                                    cell(ui, cols[0], 44.0, |ui| {
                                        ui.add(egui::Label::new(text(name, 14.0, medium(), p.text)).truncate());
                                    });
                                    let role = profile.role.as_deref().unwrap_or("");
                                    cell(ui, cols[1], 44.0, |ui| {
                                        ui.label(text(role_label(role), 14.0, FontFamily::Proportional, p.text_secondary));
                                    });
                                    cell(ui, cols[2], 44.0, |ui| {
                                        let zone = zone_of(role, my_tasks, &labels);
                                        ui.label(text(zone, 14.0, FontFamily::Proportional, p.text_secondary));
                                    });
                                    cell(ui, cols[3], 44.0, |ui| {
                                        if my_tasks.is_empty() {
                                            widgets::badge(ui, "Свободен", Tone::Neutral);
                                        } else {
                                            widgets::badge(ui, "На задаче", Tone::Success);
                                        }
                                    });
                                    cell(ui, cols[4], 44.0, |ui| {
                                        let n = if role == "admin" { "—".to_string() } else { my_tasks.len().to_string() };
                                        ui.label(text(n, 14.0, FontFamily::Proportional, p.text_secondary));
                                    });
                                    cell(ui, cols[5], 44.0, |ui| {
                                        if widgets::button(ui, "Назначить", ButtonKind::Outline, false, !self.busy).clicked() {
                                            self.assign_for = Some(profile.id.clone());
                                        }
                                    });
                                });
                            });
                        let response = row.response.interact(egui::Sense::click());
                        if response.clicked() {
                            self.selected = Some(profile.id.clone());
                            self.show_create = false;
                            self.confirm_delete = false;
                            self.sync_edit_fields(profile);
                        }
                        if index != last {
                            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, Rounding::ZERO, p.border);
                        }
                    }
                });
            });
    }

    fn sync_edit_fields(&mut self, profile: &Profile) {
        self.edit_name = profile.full_name.clone().unwrap_or_default();
        self.edit_role = profile.role.clone().unwrap_or_else(|| "inspector".into());
    }

    /// Изменение выбранного профиля.
    fn edit_form(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>, has_service_key: bool) {
        let p = palette(ui.ctx());
        let Some(id) = self.selected.clone() else { return };
        let profile = ctx.data.profiles.iter().find(|p| p.id == id);
        let current_role = profile.and_then(|p| p.role.clone()).unwrap_or_else(|| "inspector".into());
        let is_self = ctx.session.user_id == id;

        ui.horizontal(|ui| {
            ui.label(text("Сотрудник", 20.0, semibold(), p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, "Закрыть", ButtonKind::Outline, false, true).clicked() {
                    self.selected = None;
                }
            });
        });
        ui.label(text(short_id(&id), 12.0, FontFamily::Monospace, p.text_tertiary));
        ui.add_space(8.0);

        widgets::input(ui, "ФИО", &mut self.edit_name, "Фамилия Имя Отчество", false);
        ui.add_space(8.0);
        role_select(ui, "Роль", ("edit_role", id.as_str()), &mut self.edit_role);
        if self.edit_role != current_role {
            ui.label(text(
                "Смена роли доступна только администратору (RLS + триггер).",
                12.0,
                FontFamily::Proportional,
                p.warning,
            ));
        }
        ui.add_space(8.0);

        let full = ui.available_width();
        if widgets::button_w(ui, "Сохранить", ButtonKind::Primary, true, !self.busy, full).clicked() {
            self.busy = true;
            ctx.backend.send(Command::UpdateProfile {
                token: ctx.token(),
                id: id.clone(),
                full_name: Some(self.edit_name.trim().to_string()),
                role: Some(self.edit_role.clone()),
            });
        }

        if self.confirm_delete {
            ui.label(text("Удалить учётную запись? Это необратимо.", 14.0, FontFamily::Proportional, p.danger));
            ui.horizontal(|ui| {
                if widgets::button(ui, "Да, удалить", ButtonKind::Primary, false, !self.busy).clicked() {
                    self.busy = true;
                    self.confirm_delete = false;
                    ctx.backend.send(Command::DeleteProfile { id: id.clone() });
                }
                if widgets::button(ui, "Отмена", ButtonKind::Outline, false, true).clicked() {
                    self.confirm_delete = false;
                }
            });
        } else if widgets::button_w(ui, "Удалить", ButtonKind::Outline, true, has_service_key && !is_self && !self.busy, full)
            .clicked()
        {
            self.confirm_delete = true;
        }

        if is_self {
            ui.label(text(
                "Это ваша учётная запись: удаление недоступно.",
                12.0,
                FontFamily::Proportional,
                p.text_secondary,
            ));
        }
    }

    /// «Новый сотрудник» (GoTrue admin API → профиль через триггер).
    fn create_form(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>, has_service_key: bool) {
        let p = palette(ui.ctx());
        if self.new_role.is_empty() {
            self.new_role = "operator".into();
        }
        ui.label(text("Новый сотрудник", 20.0, semibold(), p.text));
        ui.add_space(8.0);

        if !has_service_key {
            ui.label(text(
                "SUPABASE_SERVICE_ROLE_KEY не задан в .env — регистрация недоступна.",
                14.0,
                FontFamily::Proportional,
                p.danger,
            ));
            ui.add_space(8.0);
        }

        ui.add_enabled_ui(has_service_key, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            widgets::input(ui, "ФИО", &mut self.new_name, "Фамилия Имя Отчество", false);
            ui.add_space(8.0);
            widgets::input(ui, "Логин", &mut self.new_email, "user@farm.local", false);
            ui.add_space(8.0);
            role_select(ui, "Роль", ("new_role", ""), &mut self.new_role);
            ui.add_space(8.0);
            widgets::input(ui, "Пароль", &mut self.new_password, "••••••••", true);
        });
        ui.add_space(8.0);
        {
            let valid = !self.new_email.trim().is_empty() && self.new_password.len() >= 8 && !self.new_name.trim().is_empty();
            let full = ui.available_width();
            if widgets::button_w(ui, "Зарегистрировать", ButtonKind::Primary, true, has_service_key && valid && !self.busy, full)
                .clicked()
            {
                self.busy = true;
                ctx.backend.send(Command::CreateProfile {
                    email: self.new_email.trim().to_string(),
                    password: self.new_password.clone(),
                    full_name: self.new_name.trim().to_string(),
                    role: self.new_role.clone(),
                });
            }
            if !valid {
                ui.label(text(
                    "Заполните ФИО, логин (email) и пароль от 8 символов.",
                    12.0,
                    FontFamily::Proportional,
                    p.text_secondary,
                ));
            }
        }
    }

    /// Окно «Назначить»: выбор открытой заявки для сотрудника.
    fn assign_window(&mut self, egui_ctx: &egui::Context, ctx: &mut ScreenCtx<'_>) {
        let Some(employee_id) = self.assign_for.clone() else { return };
        let p = palette(egui_ctx);
        let labels = present::cell_labels(ctx.data.cells);
        let name = ctx
            .data
            .profiles
            .iter()
            .find(|p| p.id == employee_id)
            .and_then(|p| p.full_name.clone())
            .unwrap_or_else(|| short_id(&employee_id));
        let open: Vec<&Incident> = ctx
            .data
            .incidents
            .iter()
            .filter(|i| matches!(i.status.as_deref(), Some("pending") | Some("accepted")))
            .collect();

        let mut keep_open = true;
        let mut chosen: Option<String> = None;
        egui::Window::new(text(format!("Назначить: {name}"), 16.0, semibold(), p.text))
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .open(&mut keep_open)
            .show(egui_ctx, |ui| {
                if open.is_empty() {
                    widgets::empty_state(ui, "Открытых заявок нет", false);
                    return;
                }
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    for incident in open {
                        let assigned = incident.assigned_to.as_deref() == Some(employee_id.as_str());
                        let resp = widgets::muted(p, 8.0)
                            .stroke(if assigned { Stroke::new(1.5f32, p.primary) } else { Stroke::NONE })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(text(present::type_label(incident.incident_type.as_deref()), 14.0, medium(), p.text));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let (sev, tone) = present::severity(incident.incident_type.as_deref());
                                        widgets::badge(ui, sev, tone);
                                    });
                                });
                                let ago = present::time_ago(incident.created_at);
                                let parts: Vec<&str> = match labels.get(&incident.cell_id) {
                                    Some(l) => vec![l.building.as_str(), l.code.as_str(), ago.as_str()],
                                    None => vec![ago.as_str()],
                                };
                                widgets::meta_row(ui, &parts, 12.0, FontFamily::Proportional, p.text_secondary);
                            })
                            .response
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            chosen = Some(incident.id.clone());
                        }
                    }
                });
            });

        if let Some(incident_id) = chosen {
            self.busy = true;
            ctx.backend.send(Command::UpdateIncident {
                token: ctx.token(),
                id: incident_id,
                patch: RestClient::assignment_patch(Some(&employee_id)),
            });
            keep_open = false;
        }
        if !keep_open {
            self.assign_for = None;
        }
    }
}

/// Ячейка таблицы фиксированной ширины.
fn cell(ui: &mut egui::Ui, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_height(height);
        ui.set_width(width);
        add(ui);
    });
}

/// Выпадающий выбор роли в стиле поля ввода.
fn role_select(ui: &mut egui::Ui, label: &str, id: (&str, &str), value: &mut String) {
    let p = palette(ui.ctx());
    ui.label(text(label, 12.0, FontFamily::Proportional, p.text_secondary));
    ui.add_space(-2.0);
    ui.spacing_mut().interact_size.y = 48.0;
    ui.visuals_mut().widgets.inactive.weak_bg_fill = p.surface;
    ui.visuals_mut().widgets.hovered.weak_bg_fill = p.surface;
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(text(role_label(value), 14.0, FontFamily::Proportional, p.text))
        .show_ui(ui, |ui| {
            for role in ROLES {
                ui.selectable_value(value, role.to_string(), role_label(role));
            }
        });
    ui.spacing_mut().interact_size.y = 32.0;
}

/// Открытые задачи по исполнителям.
fn active_tasks(incidents: &[Incident]) -> HashMap<&str, Vec<&Incident>> {
    let mut map: HashMap<&str, Vec<&Incident>> = HashMap::new();
    for incident in incidents {
        if incident.status.as_deref() == Some("accepted") {
            if let Some(who) = incident.assigned_to.as_deref() {
                map.entry(who).or_default().push(incident);
            }
        }
    }
    map
}

/// Зона: корпус текущей задачи; админ видит все.
fn zone_of(role: &str, tasks: &[&Incident], labels: &HashMap<String, present::CellLabel>) -> String {
    if role == "admin" {
        return "Все".into();
    }
    tasks
        .first()
        .and_then(|i| labels.get(&i.cell_id))
        .map(|l| l.building.clone())
        .unwrap_or_else(|| "—".into())
}

fn people_word(n: usize) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => "человек",
        (2..=4, _) => "человека",
        _ => "человек",
    }
}
