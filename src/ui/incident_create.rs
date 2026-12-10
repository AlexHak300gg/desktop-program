//! Раздел «Создать инцидент» (макет D3): оператор подаёт заявку от своего имени.
use eframe::egui::{self, FontFamily, Margin};
use crate::api::Command;

use super::present;
use super::theme::{palette, semibold};
use super::widgets::{self, text, ButtonKind};
use super::ScreenCtx;

/// Типы инцидентов (как в мобильном приложении и БД).
const INCIDENT_TYPES: [(&str, &str); 7] = [
    ("foreign_object", "Посторонний предмет"),
    ("chicken_behavior", "Ненормальное поведение цыплят"),
    ("drinker_issue", "Проблема с поилкой"),
    ("lighting", "Нарушение освещения"),
    ("room_damage", "Повреждение помещения"),
    ("equipment_failure", "Отказ оборудования"),
    ("other", "Другое"),
];

#[derive(Default)]
pub struct IncidentCreateState {
    pub busy: bool,
    pub error: Option<String>,

    selected_cell_id: Option<String>,
    selected_type: String,
    description: String,
}

impl IncidentCreateState {
    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) -> bool {
        let p = palette(ui.ctx());
        let session = ctx.session;

        widgets::page_header(
            ui,
            "Создать инцидент",
            |ui| {
                ui.label(text("Оператор подаёт заявку о проблеме в птицефабрике", 14.0, FontFamily::Proportional, p.text_secondary));
                ui.label(text(format!("Пользователь: {}", session.display_name()), 12.0, FontFamily::Proportional, p.text_secondary));
            },
            |ui| {
                if self.busy {
                    ui.spinner();
                }
            },
        );

        let labels = present::cell_labels(ctx.data.cells);
        let mut cancelled = false;

        egui::Frame::none()
            .inner_margin(Margin { left: 32.0, right: 32.0, top: 8.0, bottom: 32.0 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width().min(700.0));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 16.0);

                    // Ячейка
                    ui.label(text("Ячейка", 16.0, semibold(), p.text));
                    let cell_names: Vec<String> = ctx
                        .data
                        .cells
                        .iter()
                        .map(|c| {
                            let l = labels.get(&c.id);
                            match l {
                                Some(l) => format!("{} — {}", l.building, l.code),
                                None => format!("Ячейка №{}", c.number),
                            }
                        })
                        .collect();
                    let mut cell_idx: Option<usize> = self
                        .selected_cell_id
                        .as_ref()
                        .and_then(|id| ctx.data.cells.iter().position(|c| c.id == *id));
                    egui::ComboBox::from_id_salt("create_cell")
                        .width(ui.available_width())
                        .selected_text(cell_idx.map(|i| cell_names[i].as_str()).unwrap_or("Выберите ячейку"))
                        .show_ui(ui, |ui| {
                            for (i, name) in cell_names.iter().enumerate() {
                                if ui.selectable_label(Some(i) == cell_idx, name).clicked() {
                                    cell_idx = Some(i);
                                }
                            }
                        });
                    self.selected_cell_id = cell_idx.map(|i| ctx.data.cells[i].id.clone());
                    if cell_names.is_empty() {
                        ui.label("Нет ячеек. Добавьте их в веб-лаборатории.");
                    }

                    ui.add_space(4.0);

                    // Тип инцидента
                    ui.label(text("Тип инцидента", 16.0, semibold(), p.text));
                    egui::ComboBox::from_id_salt("create_type")
                        .width(ui.available_width())
                        .selected_text(INCIDENT_TYPES.iter().find(|(value, _)| *value == self.selected_type)
                            .map(|(_, label)| *label).unwrap_or("Выберите тип"))
                        .show_ui(ui, |ui| {
                            for (value, label) in INCIDENT_TYPES {
                                if ui.selectable_label(self.selected_type == value, label).clicked() {
                                    self.selected_type = value.to_string();
                                }
                            }
                        });

                    ui.add_space(4.0);

                    // Описание
                    ui.label(text("Описание", 16.0, semibold(), p.text));
                    egui::TextEdit::multiline(&mut self.description)
                        .desired_width(f32::INFINITY)
                        .desired_rows(6)
                        .show(ui);

                    ui.add_space(4.0);

                    if let Some(err) = &self.error {
                        ui.colored_label(p.danger, err);
                        ui.add_space(8.0);
                    }

                    let can_submit = !self.busy
                        && self.selected_cell_id.is_some()
                        && !self.selected_type.is_empty()
                        && !self.description.trim().is_empty();

                    if widgets::button(
                        ui,
                        "Отправить отчёт",
                        ButtonKind::Primary,
                        false,
                        can_submit,
                    )
                    .clicked()
                    {
                        self.submit(ctx);
                    }

                    if widgets::button(ui, "Отмена", ButtonKind::Outline, false, !self.busy)
                        .clicked()
                    {
                        *self = Self::default();
                        cancelled = true;
                    }
                });
            });
        cancelled
    }

    fn submit(&mut self, ctx: &mut ScreenCtx<'_>) {
        let cell_id = match self.selected_cell_id.clone() {
            Some(id) => id,
            None => return,
        };
        let description = self.description.trim().to_string();
        if description.is_empty() {
            return;
        }
        let incident_type = self.selected_type.clone();
        self.busy = true;
        self.error = None;
        ctx.backend.send(Command::CreateIncident {
            token: ctx.token(),
            cell_id,
            description,
            incident_type,
            latitude: None,
            longitude: None,
        });
    }

}
