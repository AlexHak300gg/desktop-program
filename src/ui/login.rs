//! Экран входа: email/пароль → Supabase Auth (в стиле экрана входа из макета).

use eframe::egui::{self, FontFamily};

use super::theme::{palette, semibold};
use super::widgets::{self, text, ButtonKind};

#[derive(Default)]
pub struct LoginState {
    pub email: String,
    pub password: String,
    pub busy: bool,
    pub error: Option<String>,
}

impl LoginState {
    /// Рисует форму. `submitted` — флаг нажатия кнопки «Войти».
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        startup_error: &Option<String>,
        server_url: &str,
        submitted: &mut bool,
    ) {
        let p = palette(ui.ctx());
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() - 560.0).max(24.0) / 2.0);

            widgets::logo(ui, 96.0);
            ui.add_space(8.0);
            ui.label(text("ФиксПро", 24.0, semibold(), p.text));
            ui.label(text("Мониторинг птицефабрики", 14.0, FontFamily::Proportional, p.text_secondary));
            ui.add_space(24.0);

            widgets::card(p).show(ui, |ui| {
                ui.set_width(342.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;

                    widgets::input(ui, "Имя пользователя", &mut self.email, "Email", false);
                    ui.add_space(12.0);
                    let password = widgets::input(ui, "Пароль", &mut self.password, "••••••••", true);
                    ui.add_space(12.0);

                    let can_submit = !self.busy
                        && !self.email.trim().is_empty()
                        && !self.password.is_empty()
                        && startup_error.is_none();
                    let enter_pressed = password.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let label = if self.busy { "Вход…" } else { "Войти" };
                    let clicked = widgets::button_w(ui, label, ButtonKind::Primary, true, can_submit, ui.available_width()).clicked();
                    if clicked || (enter_pressed && can_submit) {
                        *submitted = true;
                    }

                    if let Some(error) = &self.error {
                        ui.add_space(4.0);
                        ui.label(text(error, 14.0, FontFamily::Proportional, p.danger));
                    }
                    if let Some(error) = startup_error {
                        ui.add_space(4.0);
                        ui.label(text(format!("Ошибка конфигурации: {error}"), 14.0, FontFamily::Proportional, p.danger));
                        ui.label(text(
                            "Создай .env из .env.example в каталоге программы.",
                            12.0,
                            FontFamily::Proportional,
                            p.text_secondary,
                        ));
                    }
                });
            });

            ui.add_space(16.0);
            ui.label(text(format!("Сервер: {server_url}"), 12.0, FontFamily::Proportional, p.text_tertiary));
        });
    }
}
