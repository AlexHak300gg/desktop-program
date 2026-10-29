//! Раздел «Инциденты»: просмотр AI-анализа, кнопки «Подтвердить»/«Отклонить».

use eframe::egui;

use crate::api::models::{short_id, Incident, Profile};
use crate::api::rest::RestClient;
use crate::api::Command;

use super::{status_color, ScreenCtx};

/// Фильтр по статусу инцидента.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    All,
    Pending,
    Accepted,
    Resolved,
}

impl StatusFilter {
    const ALL: [StatusFilter; 4] = [
        StatusFilter::All,
        StatusFilter::Pending,
        StatusFilter::Accepted,
        StatusFilter::Resolved,
    ];

    fn label(self) -> &'static str {
        match self {
            StatusFilter::All => "Все",
            StatusFilter::Pending => "Новые",
            StatusFilter::Accepted => "В работе",
            StatusFilter::Resolved => "Закрытые",
        }
    }

    fn matches(self, incident: &Incident) -> bool {
        let status = incident.status.as_deref().unwrap_or("");
        match self {
            StatusFilter::All => true,
            StatusFilter::Pending => status == "pending",
            StatusFilter::Accepted => status == "accepted",
            StatusFilter::Resolved => status == "resolved",
        }
    }
}

#[derive(Default)]
pub struct IncidentsState {
    pub loading: bool,
    pub busy: bool,
    filter: StatusFilter,
    selected: Option<String>,
}

impl IncidentsState {
    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        ui.horizontal(|ui| {
            ui.heading("Инциденты");
            ui.separator();
            egui::ComboBox::from_id_salt("incident_filter")
                .selected_text(self.filter.label())
                .show_ui(ui, |ui| {
                    for filter in StatusFilter::ALL {
                        ui.selectable_value(&mut self.filter, filter, filter.label());
                    }
                });
            ui.label(format!("всего: {}", ctx.data.incidents.len()));
            if ui
                .add_enabled(!self.loading, egui::Button::new("Обновить"))
                .clicked()
            {
                self.loading = true;
                let token = ctx.token();
                ctx.backend.send(Command::LoadIncidents { token });
            }
        });
        ui.add_space(4.0);

        egui::SidePanel::left("incident_list")
            .resizable(true)
            .default_width(320.0)
            .show_inside(ui, |ui| {
                self.list(ui, ctx);
            });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            self.details(ui, ctx);
        });
    }

    fn list(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        if self.loading && ctx.data.incidents.is_empty() {
            ui.spinner();
            ui.label("Загрузка…");
            return;
        }

        let cell_numbers: std::collections::HashMap<&str, i32> = ctx
            .data
            .cells
            .iter()
            .map(|c| (c.id.as_str(), c.number))
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut shown = 0;
            for incident in ctx.data.incidents {
                if !self.filter.matches(incident) {
                    continue;
                }
                shown += 1;
                let selected = self.selected.as_deref() == Some(incident.id.as_str());
                let status = incident.status.as_deref().unwrap_or("?");
                let cell = cell_numbers
                    .get(incident.cell_id.as_str())
                    .map(|n| format!("Я{n}"))
                    .unwrap_or_else(|| "—".into());
                let created = incident
                    .created_at
                    .map(|t| t.format("%d.%m %H:%M").to_string())
                    .unwrap_or_default();
                let label = format!(
                    "{status} · {cell} · {created} · {}",
                    short_id(&incident.id)
                );
                let row = ui.horizontal(|ui| {
                    ui.colored_label(status_color(status), "●");
                    ui.selectable_label(selected, label)
                });
                if row.inner.clicked() {
                    self.selected = Some(incident.id.clone());
                }
            }
            if shown == 0 {
                ui.add_space(12.0);
                ui.label(egui::RichText::new("Инцидентов по фильтру нет.").weak());
            }
        });
    }

    fn details(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        let Some(id) = self.selected.clone() else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("Выбери инцидент, чтобы посмотреть описание и AI-анализ.")
                        .weak(),
                );
            });
            return;
        };
        let Some(incident) = ctx.data.incidents.iter().find(|i| i.id == id) else {
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new("Инцидент не найден (возможно, удалён).").weak());
            });
            return;
        };

        let incident = incident.clone();
        let status = incident.status.clone().unwrap_or_else(|| "pending".into());
        let cell_number = ctx
            .data
            .cells
            .iter()
            .find(|c| c.id == incident.cell_id)
            .map(|c| c.number);

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!("Инцидент {}", short_id(&incident.id)));
                ui.colored_label(status_color(&status), status_label(&status));
            });
            ui.add_space(6.0);

            egui::Grid::new("incident_meta")
                .num_columns(2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Ячейка").weak());
                    ui.label(
                        cell_number
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| incident.cell_id.clone()),
                    );
                    ui.end_row();

                    ui.label(egui::RichText::new("Репортёр").weak());
                    ui.label(
                        incident
                            .reporter_id
                            .as_deref()
                            .map(|id| person_name(id, ctx.data.profiles))
                            .unwrap_or_else(|| "—".into()),
                    );
                    ui.end_row();

                    ui.label(egui::RichText::new("Исполнитель").weak());
                    ui.label(
                        incident
                            .assigned_to
                            .as_deref()
                            .map(|id| person_name(id, ctx.data.profiles))
                            .unwrap_or_else(|| "—".into()),
                    );
                    ui.end_row();

                    ui.label(egui::RichText::new("Создан").weak());
                    ui.label(
                        incident
                            .created_at
                            .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
                            .unwrap_or_else(|| "—".into()),
                    );
                    ui.end_row();

                    if let Some(media) = &incident.media_url {
                        ui.label(egui::RichText::new("Медиа").weak());
                        ui.label(egui::RichText::new(media).monospace().small());
                        ui.end_row();
                    }
                });

            ui.add_space(8.0);
            ui.label(egui::RichText::new("Описание").strong());
            ui.label(incident.description.clone().unwrap_or_else(|| "—".into()));

            ui.add_space(8.0);
            ui.label(egui::RichText::new("AI-анализ").strong());
            match &incident.ai_analysis_json {
                Some(value) if !value.is_null() => {
                    let pretty = serde_json::to_string_pretty(value)
                        .unwrap_or_else(|_| value.to_string());
                    egui::Frame::group(ui.style())
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.set_max_height(260.0);
                            egui::ScrollArea::vertical()
                                .id_salt("ai_analysis")
                                .max_height(240.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(pretty).monospace().small())
                                            .wrap(),
                                    );
                                });
                        });
                }
                _ => {
                    ui.label(
                        egui::RichText::new(
                            "Анализ не выполнялся (Edge Function analyze-media работает \
                             только в Supabase-режиме).",
                        )
                        .weak(),
                    );
                }
            }

            ui.add_space(12.0);
            ui.separator();
            ui.horizontal(|ui| {
                let can_accept = status == "pending" && !self.busy;
                let can_confirm = status == "accepted" && !self.busy;
                let can_reject = matches!(status.as_str(), "pending" | "accepted") && !self.busy;

                if ui
                    .add_enabled(can_accept, egui::Button::new("Принять в работу"))
                    .on_hover_text("status: pending → accepted")
                    .clicked()
                {
                    self.send_patch(ctx, &incident.id, RestClient::status_patch("accepted"));
                }
                if ui
                    .add_enabled(can_confirm, egui::Button::new("Подтвердить"))
                    .on_hover_text("Подтвердить выполнение: status accepted → resolved")
                    .clicked()
                {
                    self.send_patch(ctx, &incident.id, RestClient::status_patch("resolved"));
                }
                if ui
                    .add_enabled(can_reject, egui::Button::new("Отклонить"))
                    .on_hover_text("Закрыть без исполнения: resolved + снять назначение")
                    .clicked()
                {
                    self.send_patch(ctx, &incident.id, RestClient::reject_patch());
                }
                if self.busy {
                    ui.spinner();
                }
            });
        });
    }

    fn send_patch(&mut self, ctx: &mut ScreenCtx<'_>, id: &str, patch: serde_json::Value) {
        self.busy = true;
        ctx.backend.send(Command::UpdateIncident {
            token: ctx.token(),
            id: id.to_string(),
            patch,
        });
    }
}

fn status_label(status: &str) -> &'static str {
    match status {
        "pending" => "новый",
        "accepted" => "в работе",
        "resolved" => "закрыт",
        _ => "неизвестно",
    }
}

/// ФИО сотрудника по id (из загруженного списка профилей), иначе короткий id.
fn person_name(id: &str, profiles: &[Profile]) -> String {
    profiles
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.full_name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| short_id(id))
}
