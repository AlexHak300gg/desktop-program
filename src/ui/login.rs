//! Экран входа: email/пароль → Supabase Auth.

use eframe::egui;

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
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.heading("Система мониторинга птицефабрики");
            ui.label(
                egui::RichText::new("Десктопный клиент администратора · этап 3")
                    .weak()
                    .italics(),
            );
            ui.add_space(24.0);

            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(18.0))
                .show(ui, |ui| {
                    ui.set_min_width(320.0);
                    ui.label(egui::RichText::new("Сервер").small().weak());
                    ui.label(egui::RichText::new(server_url).monospace());
                    ui.add_space(10.0);

                    ui.label(egui::RichText::new("Email").small());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.email)
                            .hint_text("user@farm.local")
                            .desired_width(f32::INFINITY),
                    );

                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Пароль").small());
                    let password = ui.add(
                        egui::TextEdit::singleline(&mut self.password)
                            .password(true)
                            .hint_text("••••••••")
                            .desired_width(f32::INFINITY),
                    );

                    ui.add_space(12.0);
                    let can_submit = !self.busy
                        && !self.email.trim().is_empty()
                        && !self.password.is_empty()
                        && startup_error.is_none();
                    let enter_pressed = password.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui
                        .add_enabled(
                            can_submit,
                            egui::Button::new(if self.busy {
                                "Вход…"
                            } else {
                                "Войти"
                            })
                            .min_size(egui::vec2(140.0, 28.0)),
                        )
                        .clicked()
                        || (enter_pressed && can_submit)
                    {
                        *submitted = true;
                    }

                    if let Some(error) = &self.error {
                        ui.add_space(8.0);
                        ui.colored_label(
                            egui::Color32::from_rgb(240, 110, 110),
                            error,
                        );
                    }
                    if let Some(error) = startup_error {
                        ui.add_space(8.0);
                        ui.colored_label(
                            egui::Color32::from_rgb(240, 110, 110),
                            format!("Ошибка конфигурации: {error}"),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Создай .env из .env.example в каталоге DESKTOP_PROGRAM.",
                            )
                            .small()
                            .weak(),
                        );
                    }
                });

            ui.add_space(16.0);
            ui.label(
                egui::RichText::new(
                    "Создание учётных записей — в разделе «Сотрудники» (нужен service-role ключ).",
                )
                .small()
                .weak(),
            );
        });
    }
}
