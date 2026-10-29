//! Раздел «Настройки»: профиль, тема оформления, подключение и журнал событий.

use eframe::egui::{self, FontFamily, Margin};

use super::present::FACTORY_NAME;
use super::theme::{medium, palette, semibold, ThemeMode};
use super::widgets::{self, text, ButtonKind};
use super::{realtime_badge, role_label, Level, LogEntry, ScreenCtx};

#[derive(Default)]
pub struct SettingsState;

/// Что нужно сделать оболочке после отрисовки.
#[derive(Default)]
pub struct SettingsAction {
    pub theme_changed: bool,
    pub sign_out: bool,
}

impl SettingsState {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &mut ScreenCtx<'_>,
        theme_mode: &mut ThemeMode,
        log: &mut Vec<LogEntry>,
    ) -> SettingsAction {
        let p = palette(ui.ctx());
        let mut action = SettingsAction::default();

        widgets::page_header(
            ui,
            "Настройки",
            |ui| {
                ui.label(text("Профиль, оформление и подключение", 14.0, FontFamily::Proportional, p.text_secondary));
            },
            |_| {},
        );

        egui::Frame::none()
            .inner_margin(Margin { left: 32.0, right: 32.0, top: 0.0, bottom: 32.0 })
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;

                    // Левая колонка
                    ui.allocate_ui_with_layout(
                        egui::vec2(420.0, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 16.0;
                            widgets::card(p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    widgets::avatar(ui, ctx.session.display_name(), 44.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(text(ctx.session.display_name(), 16.0, semibold(), p.text));
                                        let role = ctx.session.role.as_deref().map(role_label).unwrap_or("Сотрудник");
                                        widgets::meta_row(ui, &[role, FACTORY_NAME], 12.0, FontFamily::Proportional, p.text_secondary);
                                    });
                                });
                                ui.add_space(4.0);
                                ui.label(text(&ctx.session.email, 12.0, FontFamily::Proportional, p.text_tertiary));
                            });

                            widgets::card(p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(text("Оформление", 12.0, medium(), p.text_secondary));
                                ui.horizontal(|ui| {
                                    for mode in ThemeMode::ALL {
                                        if widgets::chip(ui, mode.label(), *theme_mode == mode).clicked() && *theme_mode != mode {
                                            *theme_mode = mode;
                                            action.theme_changed = true;
                                        }
                                    }
                                });
                            });

                            widgets::card(p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(text("Подключение", 12.0, medium(), p.text_secondary));
                                widgets::param(ui, "Сервер", |ui| {
                                    ui.add(
                                        egui::Label::new(text(ctx.backend.config().base(), 14.0, medium(), p.text)).truncate(),
                                    );
                                });
                                widgets::param(ui, "Realtime", |ui| {
                                    let (color, label) = realtime_badge(ctx.data.realtime);
                                    ui.label(text(label, 14.0, medium(), color));
                                });
                            });

                            if widgets::button_w(ui, "Выйти из аккаунта", ButtonKind::Outline, true, true, ui.available_width())
                                .clicked()
                            {
                                action.sign_out = true;
                            }
                        },
                    );

                    // Журнал
                    widgets::card(p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(ui.available_height());
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(text("Журнал событий", 20.0, semibold(), p.text));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::button(ui, "Очистить", ButtonKind::Outline, false, !log.is_empty()).clicked() {
                                    log.clear();
                                }
                            });
                        });
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                if log.is_empty() {
                                    widgets::empty_state(ui, "Событий пока нет", false);
                                }
                                for entry in log.iter() {
                                    let color = match entry.level {
                                        Level::Info => p.text,
                                        Level::Error => p.danger,
                                    };
                                    let time = entry.time.with_timezone(&chrono::Local).format("%H:%M:%S").to_string();
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(text(time, 12.0, FontFamily::Monospace, p.text_tertiary));
                                        ui.label(text(&entry.text, 13.0, FontFamily::Proportional, color));
                                    });
                                }
                            });
                        });
                    });
                });
            });

        action
    }
}
