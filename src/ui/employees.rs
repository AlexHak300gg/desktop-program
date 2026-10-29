//! Раздел «Сотрудники»: CRUD над `profiles` (по ТЗ — только для admin).

use eframe::egui;

use crate::api::models::{short_id, Profile};
use crate::api::Command;

use super::{role_label, ScreenCtx};

const ROLES: [&str; 3] = ["admin", "operator", "inspector"];

#[derive(Default)]
pub struct EmployeesState {
    pub loading: bool,
    pub busy: bool,
    pub selected: Option<String>,
    pub show_create: bool,
    pub confirm_delete: bool,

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
        let has_service_key = ctx.backend.config().has_service_role();

        ui.horizontal(|ui| {
            ui.heading("Сотрудники");
            ui.separator();
            if ui
                .add_enabled(!self.loading && !self.busy, egui::Button::new("Обновить"))
                .clicked()
            {
                self.loading = true;
                let token = ctx.token();
                ctx.backend.send(Command::LoadProfiles { token });
            }
            if ui
                .add_enabled(has_service_key && !self.busy, egui::Button::new("＋ Сотрудник"))
                .clicked()
            {
                self.show_create = true;
                self.selected = None;
                self.confirm_delete = false;
            }
            if !has_service_key {
                ui.colored_label(
                    egui::Color32::from_rgb(230, 180, 60),
                    "service-role ключ не задан: создание/удаление недоступны",
                );
            }
        });

        ui.add_space(6.0);

        egui::SidePanel::right("employee_edit")
            .resizable(true)
            .default_width(300.0)
            .show_inside(ui, |ui| {
                if self.show_create {
                    self.create_form(ui, ctx, has_service_key);
                } else {
                    self.edit_form(ui, ctx, has_service_key);
                }
            });

        self.list(ui, ctx);
    }

    /// Таблица сотрудников.
    fn list(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        if self.loading {
            ui.spinner();
            ui.label("Загрузка списка…");
            return;
        }
        if ctx.data.profiles.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(
                        "Нет данных. Нажми «Обновить» — список зависит от RLS-политик: \
                         админ видит всех, остальные только себя.",
                    )
                    .weak(),
                );
            });
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("profiles_grid")
                .num_columns(4)
                .striped(true)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("ФИО").strong());
                    ui.label(egui::RichText::new("Роль").strong());
                    ui.label(egui::RichText::new("ID").strong());
                    ui.label(egui::RichText::new("Создан").strong());
                    ui.end_row();

                    for profile in ctx.data.profiles {
                        let selected = self.selected.as_deref() == Some(profile.id.as_str());
                        let name = profile
                            .full_name
                            .clone()
                            .filter(|n| !n.trim().is_empty())
                            .unwrap_or_else(|| "—".to_string());
                        if ui.selectable_label(selected, name).clicked() {
                            self.selected = Some(profile.id.clone());
                            self.show_create = false;
                            self.confirm_delete = false;
                            self.sync_edit_fields(profile);
                        }
                        let role = profile.role.as_deref().unwrap_or("—");
                        ui.colored_label(status_dot_color(role), role_label(role));
                        ui.label(egui::RichText::new(short_id(&profile.id)).monospace().small());
                        ui.label(
                            profile
                                .created_at
                                .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                                .unwrap_or_else(|| "—".to_string()),
                        );
                        ui.end_row();
                    }
                });
        });
    }

    fn sync_edit_fields(&mut self, profile: &Profile) {
        self.edit_name = profile.full_name.clone().unwrap_or_default();
        self.edit_role = profile.role.clone().unwrap_or_else(|| "inspector".into());
    }

    /// Панель изменения выбранного профиля.
    fn edit_form(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>, has_service_key: bool) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Изменение").strong());
        ui.separator();

        let Some(id) = self.selected.clone() else {
            ui.label(
                egui::RichText::new("Выбери сотрудника в списке слева.").weak(),
            );
            if !has_service_key {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(
                        "Создание новых учётных записей требует SUPABASE_SERVICE_ROLE_KEY \
                         в .env (GoTrue admin API).",
                    )
                    .small()
                    .weak(),
                );
            }
            return;
        };

        let profile = ctx.data.profiles.iter().find(|p| p.id == id);
        let current_role = profile
            .and_then(|p| p.role.clone())
            .unwrap_or_else(|| "inspector".into());
        let is_self = ctx.session.user_id == id;

        ui.label(egui::RichText::new("ID").small().weak());
        ui.label(egui::RichText::new(short_id(&id)).monospace().small());

        ui.add_space(6.0);
        ui.label(egui::RichText::new("ФИО").small());
        ui.add(
            egui::TextEdit::singleline(&mut self.edit_name)
                .hint_text("Иванов Иван Иванович")
                .desired_width(f32::INFINITY),
        );

        ui.add_space(6.0);
        ui.label(egui::RichText::new("Роль").small());
        egui::ComboBox::from_id_salt("employee_role")
            .selected_text(role_label(&self.edit_role))
            .show_ui(ui, |ui| {
                for role in ROLES {
                    ui.selectable_value(&mut self.edit_role, role.to_string(), role_label(role));
                }
            });
        if self.edit_role != current_role {
            ui.colored_label(
                egui::Color32::from_rgb(230, 180, 60),
                "Смена роли доступна только администратору (RLS + триггер).",
            );
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.busy, egui::Button::new("Сохранить"))
                .clicked()
            {
                self.busy = true;
                ctx.backend.send(Command::UpdateProfile {
                    token: ctx.token(),
                    id: id.clone(),
                    full_name: Some(self.edit_name.trim().to_string()),
                    role: Some(self.edit_role.clone()),
                });
            }
            if ui
                .add_enabled(has_service_key && !is_self && !self.busy, egui::Button::new("Удалить"))
                .clicked()
            {
                self.confirm_delete = true;
            }
        });

        if self.confirm_delete {
            ui.add_space(8.0);
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(240, 110, 110),
                        "Удалить учётную запись? Это необратимо.",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Да, удалить").clicked() {
                            self.busy = true;
                            self.confirm_delete = false;
                            ctx.backend.send(Command::DeleteProfile { id: id.clone() });
                        }
                        if ui.button("Отмена").clicked() {
                            self.confirm_delete = false;
                        }
                    });
                });
        }

        if is_self {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Это ваша учётная запись: удаление недоступно.")
                    .small()
                    .weak(),
            );
        }
    }

    /// Форма создания сотрудника (GoTrue admin API → профиль через триггер).
    fn create_form(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>, has_service_key: bool) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Новый сотрудник").strong());
        ui.separator();

        if !has_service_key {
            ui.colored_label(
                egui::Color32::from_rgb(240, 110, 110),
                "SUPABASE_SERVICE_ROLE_KEY не задан в .env — GoTrue admin API недоступен.",
            );
            if ui.button("Закрыть").clicked() {
                self.show_create = false;
            }
            return;
        }

        ui.label(egui::RichText::new("Email").small());
        ui.add(
            egui::TextEdit::singleline(&mut self.new_email)
                .hint_text("user@farm.local")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Пароль").small());
        ui.add(
            egui::TextEdit::singleline(&mut self.new_password)
                .password(true)
                .hint_text("минимум 8 символов")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new("ФИО").small());
        ui.add(
            egui::TextEdit::singleline(&mut self.new_name)
                .hint_text("Иванов Иван Иванович")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Роль").small());
        egui::ComboBox::from_id_salt("new_employee_role")
            .selected_text(role_label(&self.new_role))
            .show_ui(ui, |ui| {
                for role in ROLES {
                    ui.selectable_value(&mut self.new_role, role.to_string(), role_label(role));
                }
            });

        ui.add_space(12.0);
        let valid = !self.new_email.trim().is_empty()
            && self.new_password.len() >= 8
            && !self.new_name.trim().is_empty();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(valid && !self.busy, egui::Button::new("Создать"))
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
            if ui.button("Отмена").clicked() {
                self.show_create = false;
            }
        });
        if !valid {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Заполни email, пароль (≥8 символов) и ФИО.")
                    .small()
                    .weak(),
            );
        }
    }
}

fn status_dot_color(role: &str) -> egui::Color32 {
    match role {
        "admin" => egui::Color32::from_rgb(230, 120, 200),
        "operator" => egui::Color32::from_rgb(90, 160, 240),
        _ => egui::Color32::from_rgb(110, 190, 120),
    }
}
