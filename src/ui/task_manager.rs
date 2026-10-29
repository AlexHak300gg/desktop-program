//! Раздел «Задачи»: назначение инцидентов на сотрудников (`assigned_to`).

use eframe::egui;

use crate::api::models::{short_id, Incident};
use crate::api::rest::RestClient;
use crate::api::Command;

use super::{role_label, status_color, ScreenCtx};

#[derive(Default)]
pub struct TasksState {
    pub loading: bool,
    pub busy: bool,
    selected_incident: Option<String>,
    selected_employee: Option<String>,
}

impl TasksState {
    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        ui.horizontal(|ui| {
            ui.heading("Назначение задач");
            ui.separator();
            ui.label(format!("инцидентов: {}", ctx.data.incidents.len()));
            if ui
                .add_enabled(!self.loading, egui::Button::new("Обновить"))
                .clicked()
            {
                self.loading = true;
                let token = ctx.token();
                ctx.backend.send(Command::LoadIncidents { token });
                let token = ctx.token();
                ctx.backend.send(Command::LoadProfiles { token });
            }
        });
        ui.add_space(4.0);

        egui::SidePanel::right("assign_form")
            .resizable(true)
            .default_width(300.0)
            .show_inside(ui, |ui| {
                self.form(ui, ctx);
            });

        self.assignments(ui, ctx);
    }

    /// Таблица действующих назначений.
    fn assignments(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        if self.loading && ctx.data.incidents.is_empty() {
            ui.spinner();
            ui.label("Загрузка…");
            return;
        }

        let assigned: Vec<&Incident> = ctx
            .data
            .incidents
            .iter()
            .filter(|i| i.assigned_to.is_some())
            .collect();

        if assigned.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(
                        "Назначений нет. Выбери инцидент и сотрудника справа, \
                         затем нажми «Назначить».",
                    )
                    .weak(),
                );
            });
            return;
        }

        let cell_numbers: std::collections::HashMap<&str, i32> = ctx
            .data
            .cells
            .iter()
            .map(|c| (c.id.as_str(), c.number))
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("assignments_grid")
                .num_columns(5)
                .striped(true)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Инцидент").strong());
                    ui.label(egui::RichText::new("Ячейка").strong());
                    ui.label(egui::RichText::new("Статус").strong());
                    ui.label(egui::RichText::new("Исполнитель").strong());
                    ui.label(egui::RichText::new("Создан").strong());
                    ui.end_row();

                    for incident in assigned {
                        let selected = self.selected_incident.as_deref() == Some(incident.id.as_str());
                        if ui
                            .selectable_label(selected, short_id(&incident.id))
                            .clicked()
                        {
                            self.selected_incident = Some(incident.id.clone());
                        }
                        let cell = cell_numbers
                            .get(incident.cell_id.as_str())
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "—".into());
                        ui.label(cell);
                        let status = incident.status.as_deref().unwrap_or("?");
                        ui.colored_label(status_color(status), status);
                        ui.label(incident.assigned_to.as_deref().map(|id| {
                            ctx.data
                                .profiles
                                .iter()
                                .find(|p| p.id == id)
                                .and_then(|p| p.full_name.clone())
                                .filter(|n| !n.trim().is_empty())
                                .unwrap_or_else(|| short_id(id))
                        }).unwrap_or_else(|| "—".into()));
                        ui.label(
                            incident
                                .created_at
                                .map(|t| t.format("%d.%m %Y %H:%M").to_string())
                                .unwrap_or_default(),
                        );
                        ui.end_row();
                    }
                });
        });
    }

    /// Панель выбора инцидента и исполнителя.
    fn form(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Назначить").strong());
        ui.separator();

        ui.label(egui::RichText::new("Инцидент").small());
        let current_incident = self
            .selected_incident
            .as_deref()
            .map(short_id)
            .unwrap_or_else(|| "—".into());
        egui::ComboBox::from_id_salt("task_incident")
            .selected_text(current_incident)
            .width(240.0)
            .show_ui(ui, |ui| {
                for incident in ctx.data.incidents {
                    let status = incident.status.as_deref().unwrap_or("?");
                    let cell = ctx
                        .data
                        .cells
                        .iter()
                        .find(|c| c.id == incident.cell_id)
                        .map(|n| n.number)
                        .map(|n| format!("Я{n}"))
                        .unwrap_or_else(|| "—".into());
                    let label = format!("{} · {cell} · {status}", short_id(&incident.id));
                    ui.selectable_value(
                        &mut self.selected_incident,
                        Some(incident.id.clone()),
                        label,
                    );
                }
            });

        ui.add_space(8.0);
        ui.label(egui::RichText::new("Сотрудник").small());
        let current_employee = self
            .selected_employee
            .as_deref()
            .and_then(|id| ctx.data.profiles.iter().find(|p| p.id == id))
            .map(|p| {
                format!(
                    "{} · {}",
                    p.full_name
                        .clone()
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or_else(|| short_id(&p.id)),
                    role_label(p.role.as_deref().unwrap_or(""))
                )
            })
            .unwrap_or_else(|| "—".into());
        egui::ComboBox::from_id_salt("task_employee")
            .selected_text(current_employee)
            .width(240.0)
            .show_ui(ui, |ui| {
                for profile in ctx.data.profiles {
                    let name = profile
                        .full_name
                        .clone()
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or_else(|| short_id(&profile.id));
                    let label = format!("{} · {}", name, role_label(profile.role.as_deref().unwrap_or("")));
                    ui.selectable_value(
                        &mut self.selected_employee,
                        Some(profile.id.clone()),
                        label,
                    );
                }
            });

        let selected_incident = self.selected_incident.clone();
        let selected_employee = self.selected_employee.clone();
        let incident = selected_incident
            .as_deref()
            .and_then(|id| ctx.data.incidents.iter().find(|i| i.id == id));
        let is_assigned = incident
            .and_then(|i| i.assigned_to.clone())
            .is_some();
        let status = incident.and_then(|i| i.status.clone()).unwrap_or_default();
        let assignable = matches!(status.as_str(), "pending" | "accepted");

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    selected_incident.is_some()
                        && selected_employee.is_some()
                        && !self.busy
                        && assignable,
                    egui::Button::new("Назначить"),
                )
                .on_hover_text("update incidents.assigned_to")
                .clicked()
            {
                self.busy = true;
                let id = selected_incident.clone().unwrap_or_default();
                let employee = selected_employee.clone().unwrap_or_default();
                ctx.backend.send(Command::UpdateIncident {
                    token: ctx.token(),
                    id,
                    patch: RestClient::assignment_patch(Some(&employee)),
                });
            }
            if ui
                .add_enabled(is_assigned && !self.busy, egui::Button::new("Снять"))
                .on_hover_text("assigned_to = null")
                .clicked()
            {
                self.busy = true;
                let id = selected_incident.clone().unwrap_or_default();
                ctx.backend.send(Command::UpdateIncident {
                    token: ctx.token(),
                    id,
                    patch: RestClient::assignment_patch(None),
                });
            }
            if self.busy {
                ui.spinner();
            }
        });

        if !assignable && incident.is_some() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Назначать можно только новые или активные инциденты.")
                    .small()
                    .weak(),
            );
        }

        ui.add_space(16.0);
        ui.label(egui::RichText::new("Сводка по сотрудникам").strong());
        ui.separator();
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for incident in ctx.data.incidents.iter().filter(|i| i.assigned_to.is_some()) {
            if let Some(id) = incident.assigned_to.as_deref() {
                *counts.entry(id).or_insert(0) += 1;
            }
        }
        if counts.is_empty() {
            ui.label(egui::RichText::new("—").weak());
        } else {
            for profile in ctx.data.profiles {
                if let Some(count) = counts.get(profile.id.as_str()) {
                    ui.horizontal(|ui| {
                        ui.label(
                            profile
                                .full_name
                                .clone()
                                .filter(|n| !n.trim().is_empty())
                                .unwrap_or_else(|| short_id(&profile.id)),
                        );
                        ui.label(egui::RichText::new(format!("{count}")).strong());
                    });
                }
            }
        }
    }
}
