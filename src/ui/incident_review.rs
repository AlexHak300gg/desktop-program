//! Раздел «Инциденты» (макет D1): заявки операторов, снимок с рамкой ИИ,
//! назначение исполнителя, «Подтвердить» / «Отклонить».

use eframe::egui::{self, vec2, Color32, FontFamily, Margin, Rounding, Stroke};

use crate::api::models::{short_id, Incident, Profile};
use crate::api::rest::RestClient;
use crate::api::Command;

use super::present::{self, ReviewState};
use super::theme::{medium, palette, semibold};
use super::widgets::{self, text, ButtonKind, Icon, Tone};
use super::ScreenCtx;

/// Фильтр заявок (чипы под заголовком).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    Pending,
    Confirmed,
    Rejected,
    All,
}

impl StatusFilter {
    const ALL: [StatusFilter; 4] = [
        StatusFilter::Pending,
        StatusFilter::Confirmed,
        StatusFilter::Rejected,
        StatusFilter::All,
    ];

    fn label(self) -> &'static str {
        match self {
            StatusFilter::Pending => "Ожидают проверки",
            StatusFilter::Confirmed => "Подтверждены",
            StatusFilter::Rejected => "Отклонены",
            StatusFilter::All => "Все",
        }
    }

    fn matches(self, incident: &Incident) -> bool {
        match self {
            StatusFilter::All => true,
            StatusFilter::Pending => present::review_state(incident) == ReviewState::Pending,
            StatusFilter::Confirmed => present::review_state(incident) == ReviewState::Confirmed,
            StatusFilter::Rejected => present::review_state(incident) == ReviewState::Rejected,
        }
    }
}

#[derive(Default)]
pub struct IncidentsState {
    pub loading: bool,
    pub busy: bool,
    filter: StatusFilter,
    search: String,
    selected: Option<String>,
}

impl IncidentsState {
    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        let p = palette(ui.ctx());

        // Верхняя панель
        let name = ctx.session.display_name().to_string();
        widgets::page_header(
            ui,
            "Инциденты",
            |ui| {
                ui.label(text("Заявки отправленные операторами", 14.0, FontFamily::Proportional, p.text_secondary));
            },
            |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                widgets::avatar(ui, &name, 40.0);
                widgets::search_box(ui, &mut self.search, "Поиск по инцидентам", 280.0);
            },
        );

        // Фильтры
        egui::Frame::none()
            .inner_margin(Margin { left: 32.0, right: 32.0, top: 0.0, bottom: 16.0 })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for filter in StatusFilter::ALL {
                        if widgets::chip(ui, filter.label(), self.filter == filter).clicked() {
                            self.filter = filter;
                        }
                    }
                    if self.loading {
                        ui.spinner();
                    }
                });
            });

        let labels = present::cell_labels(ctx.data.cells);
        let query = self.search.trim().to_lowercase();
        let visible: Vec<&Incident> = ctx
            .data
            .incidents
            .iter()
            .filter(|i| self.filter.matches(i))
            .filter(|i| {
                query.is_empty()
                    || present::type_label(i.incident_type.as_deref()).to_lowercase().contains(&query)
                    || i.description.as_deref().unwrap_or("").to_lowercase().contains(&query)
                    || labels.get(&i.cell_id).is_some_and(|l| l.code.to_lowercase().contains(&query))
            })
            .collect();

        if self.selected.as_ref().map_or(true, |id| !visible.iter().any(|i| &i.id == id)) {
            self.selected = visible.first().map(|i| i.id.clone());
        }

        // Контент: список 420 + детали
        egui::Frame::none()
            .inner_margin(Margin { left: 32.0, right: 32.0, top: 0.0, bottom: 32.0 })
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    ui.allocate_ui_with_layout(
                        vec2(420.0, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical().id_salt("incident_list").show(ui, |ui| {
                                ui.set_width(420.0);
                                ui.spacing_mut().item_spacing.y = 12.0;
                                if self.loading && ctx.data.incidents.is_empty() {
                                    widgets::empty_state(ui, "Загрузка заявок…", true);
                                } else if visible.is_empty() {
                                    widgets::empty_state(ui, "Заявок по фильтру нет", false);
                                }
                                for incident in &visible {
                                    let selected = self.selected.as_deref() == Some(incident.id.as_str());
                                    if request_card(ui, incident, labels.get(&incident.cell_id), selected).clicked() {
                                        self.selected = Some(incident.id.clone());
                                    }
                                }
                            });
                        },
                    );

                    ui.vertical(|ui| {
                        self.details(ui, ctx, &labels);
                    });
                });
            });
    }

    fn details(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>, labels: &std::collections::HashMap<String, present::CellLabel>) {
        let p = palette(ui.ctx());
        let Some(incident) = self
            .selected
            .as_ref()
            .and_then(|id| ctx.data.incidents.iter().find(|i| &i.id == id))
            .cloned()
        else {
            widgets::card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::empty_state(ui, "Выберите заявку слева", false);
            });
            return;
        };

        let (sev_text, sev_tone) = present::severity(incident.incident_type.as_deref());
        let label = labels.get(&incident.cell_id);
        let ai = incident.ai_analysis_json.as_ref().filter(|v| !v.is_null());
        let confidence = present::ai_confidence(ai);
        let state = present::review_state(&incident);
        let status = incident.status.clone().unwrap_or_else(|| "pending".into());

        widgets::card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 16.0;

            ui.horizontal(|ui| {
                ui.label(text(present::type_label(incident.incident_type.as_deref()), 20.0, semibold(), p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::badge(ui, sev_text, sev_tone);
                });
            });

            if present::ai_bbox(ai).is_some() {
                snapshot(ui, &incident, ai, confidence);
            }

            // Параметры
            ui.columns(4, |cols| {
                widgets::param(&mut cols[0], "Корпус / ячейка", |ui| match label {
                    Some(l) => widgets::meta_row(ui, &[&l.building, &l.code], 14.0, medium(), p.text),
                    None => {
                        ui.label(text("—", 14.0, medium(), p.text));
                    }
                });
                widgets::param(&mut cols[1], "Оператор", |ui| {
                    let who = incident
                        .reporter_id
                        .as_deref()
                        .map(|id| person_name(id, ctx.data.profiles))
                        .unwrap_or_else(|| "—".into());
                    ui.add(egui::Label::new(text(who, 14.0, medium(), p.text)).truncate());
                });
                widgets::param(&mut cols[2], "Время", |ui| {
                    let time = incident
                        .created_at
                        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
                        .unwrap_or_else(|| "—".into());
                    ui.label(text(time, 14.0, medium(), p.text));
                });
                widgets::param(&mut cols[3], "Результат ИИ", |ui| {
                    if let Some((label, tone)) = vision_badge(&incident) {
                        widgets::badge(ui, label, tone);
                    } else {
                        ui.label(text("Без вложения", 14.0, medium(), p.text));
                    }
                });
            });

            if let Some(desc) = incident.description.as_deref().filter(|d| !d.trim().is_empty()) {
                ui.label(text(desc, 14.0, FontFamily::Proportional, p.text));
            }
            if let Some(analysis) = ai {
                if let Some(summary) = analysis["summary"].as_str() {
                    ui.label(text(summary, 14.0, FontFamily::Proportional, p.text));
                }
                if let Some(hazards) = analysis["hazards"].as_array() {
                    for hazard in hazards.iter().filter_map(serde_json::Value::as_str) {
                        ui.label(text(format!("• {hazard}"), 14.0, FontFamily::Proportional, p.text));
                    }
                }
            }

            // Действия
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let open = matches!(status.as_str(), "pending" | "accepted");
                let admin = ctx.session.is_admin();
                let mine = incident.assigned_to.as_deref() == Some(ctx.session.user_id.as_str());
                let repairman = ctx.session.role.as_deref() == Some("operator");

                let assign_width = (ui.available_width() - 314.0).max(200.0);
                ui.allocate_ui_with_layout(vec2(assign_width, 72.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(text("Назначить исполнителя", 12.0, FontFamily::Proportional, p.text_secondary));
                    let current = incident.assigned_to.as_deref().map(|id| person_name(id, ctx.data.profiles));
                    let mut chosen: Option<String> = None;
                    ui.add_enabled_ui(admin && open && !self.busy, |ui| {
                        ui.spacing_mut().interact_size.y = 48.0;
                        ui.spacing_mut().button_padding = vec2(16.0, 8.0);
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = p.surface;
                        ui.visuals_mut().widgets.hovered.weak_bg_fill = p.surface;
                        let combo_text = match &current {
                            Some(name) => text(name.clone(), 14.0, FontFamily::Proportional, p.text),
                            None => text("Выберите сотрудника", 14.0, FontFamily::Proportional, p.text_tertiary),
                        };
                        egui::ComboBox::from_id_salt(("assign", incident.id.as_str()))
                            .width(ui.available_width())
                            .height(320.0)
                            .selected_text(combo_text)
                            .show_ui(ui, |ui| {
                                for profile in ctx.data.profiles.iter().filter(|p| p.role.as_deref() == Some("operator")) {
                                    let name = profile
                                        .full_name
                                        .clone()
                                        .filter(|n| !n.trim().is_empty())
                                        .unwrap_or_else(|| short_id(&profile.id));
                                    let is_current = incident.assigned_to.as_deref() == Some(profile.id.as_str());
                                    if ui.selectable_label(is_current, name).clicked() {
                                        chosen = Some(profile.id.clone());
                                    }
                                }
                            });
                    });
                    if let Some(id) = chosen {
                        self.send_patch(ctx, &incident.id, RestClient::assignment_patch(Some(&id)));
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let confirm_label = if status == "accepted" { "Завершить" } else { "Принять в работу" };
                    let can_work = repairman && (mine || (status == "pending" && incident.assigned_to.is_none()));
                    let can_confirm = open && !self.busy && (admin || can_work);
                    if widgets::button(ui, confirm_label, ButtonKind::Primary, true, can_confirm)
                        .on_hover_text(if status == "accepted" { "accepted → resolved" } else { "pending → accepted" })
                        .clicked()
                    {
                        let next = if status == "accepted" { "resolved" } else { "accepted" };
                        let mut patch = RestClient::status_patch(next);
                        if repairman && status == "pending" {
                            patch["assigned_to"] = serde_json::json!(ctx.session.user_id);
                        }
                        self.send_patch(ctx, &incident.id, patch);
                    }
                    if widgets::button(ui, "Отклонить", ButtonKind::Outline, true, admin && open && !self.busy)
                        .on_hover_text("Закрыть без исполнения")
                        .clicked()
                    {
                        self.send_patch(ctx, &incident.id, RestClient::reject_patch());
                    }
                    if self.busy {
                        ui.spinner();
                    }
                });
            });

            if state != ReviewState::Pending {
                let note = match state {
                    ReviewState::Confirmed if status == "resolved" => "Заявка выполнена",
                    ReviewState::Confirmed => "Заявка подтверждена и передана в работу",
                    ReviewState::Rejected => "Заявка отклонена",
                    ReviewState::Pending => "",
                };
                ui.label(text(note, 12.0, FontFamily::Proportional, p.text_secondary));
            }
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

/// Карточка заявки в списке: фото 72, заголовок, «Корпус | A-6 | 5 мин назад», бейджи.
fn request_card(
    ui: &mut egui::Ui,
    incident: &Incident,
    label: Option<&present::CellLabel>,
    selected: bool,
) -> egui::Response {
    let p = palette(ui.ctx());
    let stroke = if selected { Stroke::new(2.0f32, p.primary) } else { Stroke::new(1.0f32, p.border) };
    let frame = egui::Frame::none()
        .fill(p.surface)
        .stroke(stroke)
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                // Фото
                let (rect, _) = ui.allocate_exact_size(vec2(72.0, 72.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, Rounding::same(8.0), p.surface_muted);
                let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_center_size(rect.center(), vec2(24.0, 24.0))));
                widgets::icon(&mut icon_ui, Icon::Image, 24.0, p.text_secondary);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add(
                        egui::Label::new(text(present::type_label(incident.incident_type.as_deref()), 16.0, semibold(), p.text))
                            .truncate(),
                    );
                    let ago = present::time_ago(incident.created_at);
                    let parts: Vec<&str> = match label {
                        Some(l) => vec![l.building.as_str(), l.code.as_str(), ago.as_str()],
                        None => vec![ago.as_str()],
                    };
                    widgets::meta_row(ui, &parts, 12.0, FontFamily::Proportional, p.text_secondary);
                    widgets::row(ui, 24.0, |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (sev, tone) = present::severity(incident.incident_type.as_deref());
                        widgets::badge(ui, sev, tone);
                        if let Some((label, tone)) = vision_badge(incident) {
                            widgets::badge(ui, label, tone);
                        }
                    });
                });
            });
        });
    let response = frame.response.interact(egui::Sense::click());
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn vision_badge(incident: &Incident) -> Option<(&'static str, Tone)> {
    let analysis = incident.ai_analysis_json.as_ref();
    let status = analysis.and_then(|v| v["status"].as_str());
    let label = analysis.and_then(|v| v["label"].as_str());
    match (status, label) {
        (Some("error"), _) => Some(("Ошибка анализа", Tone::Danger)),
        (Some("retry"), _) => Some(("Повтор анализа", Tone::Info)),
        (Some("complete"), Some("danger")) => Some(("ИИ: есть признаки опасности", Tone::Danger)),
        (Some("complete"), Some("no_visible_hazard")) => Some(("ИИ: видимых признаков нет", Tone::Info)),
        (Some("complete"), _) => Some(("ИИ: неясно", Tone::Info)),
        _ if analysis.is_some() => Some(("Анализ сохранён", Tone::Info)),
        _ if incident.media_url.is_some() => Some(("Ожидает анализа", Tone::Info)),
        _ => None,
    }
}

/// Снимок 260 px: тёмный градиент (или фото), рамка и подпись объекта, найденного ИИ.
fn snapshot(ui: &mut egui::Ui, incident: &Incident, ai: Option<&serde_json::Value>, confidence: Option<f64>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 260.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    // Вертикальный градиент #4D525C → #171A1F со скруглением 12.
    let top = Color32::from_rgb(0x4D, 0x52, 0x5C);
    let bottom = Color32::from_rgb(0x17, 0x1A, 0x1F);
    painter.rect_filled(rect, Rounding::same(12.0), bottom);
    let mut mesh = egui::Mesh::default();
    let inner = rect.shrink2(vec2(0.0, 12.0));
    mesh.colored_vertex(inner.left_top(), top);
    mesh.colored_vertex(inner.right_top(), top);
    mesh.colored_vertex(inner.right_bottom(), bottom);
    mesh.colored_vertex(inner.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.rect_filled(egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.right(), rect.top() + 12.0)), Rounding { nw: 12.0, ne: 12.0, sw: 0.0, se: 0.0 }, top);
    painter.add(mesh);

    let Some(bbox) = present::ai_bbox(ai) else {
        if ai.is_none() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "ИИ-анализ ещё не выполнен",
                egui::FontId::new(14.0, FontFamily::Proportional),
                Color32::from_rgb(0xF2, 0xF4, 0xF7),
            );
        }
        return;
    };
    let red = Color32::from_rgb(0xFF, 0x63, 0x69);
    let r = egui::Rect::from_min_size(
        rect.min + vec2(bbox[0] * rect.width(), bbox[1] * rect.height()),
        vec2(bbox[2] * rect.width(), bbox[3] * rect.height()),
    );
    painter.rect_stroke(r, Rounding::same(6.0), Stroke::new(3.0f32, red));

    // Подпись: «Посторонний объект | 0.94» на красной плашке.
    let name = present::ai_label(ai).unwrap_or_else(|| present::type_label(incident.incident_type.as_deref()).to_string());
    let font = egui::FontId::new(12.0, medium());
    let g_name = painter.layout_no_wrap(name, font.clone(), Color32::WHITE);
    let g_conf = confidence.map(|c| painter.layout_no_wrap(format!("{c:.2}"), font, Color32::WHITE));
    let width = g_name.size().x + g_conf.as_ref().map_or(0.0, |g| g.size().x + 17.0) + 16.0;
    let tag = egui::Rect::from_min_size(egui::pos2(r.left(), r.top() - 24.0), vec2(width, 22.0));
    painter.rect_filled(tag, Rounding::same(8.0), red);
    let mut x = tag.left() + 8.0;
    let y = tag.center().y;
    painter.galley(egui::pos2(x, y - g_name.size().y / 2.0), g_name.clone(), Color32::WHITE);
    x += g_name.size().x + 8.0;
    if let Some(g) = g_conf {
        painter.rect_filled(
            egui::Rect::from_center_size(egui::pos2(x, y), vec2(1.0, 11.0)),
            Rounding::ZERO,
            Color32::from_white_alpha(102),
        );
        x += 9.0;
        painter.galley(egui::pos2(x, y - g.size().y / 2.0), g, Color32::WHITE);
    }
}

/// ФИО сотрудника по id (из загруженного списка профилей), иначе короткий id.
pub fn person_name(id: &str, profiles: &[Profile]) -> String {
    profiles
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.full_name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| short_id(id))
}
