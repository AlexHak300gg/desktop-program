//! Компоненты макета ФиксПро поверх egui: чипы, кнопки-пилюли, бейджи,
//! строки с разделителями, поля ввода, карточки, иконки.

use eframe::egui::{
    self, vec2, Align, Color32, FontFamily, FontId, Frame, Galley, Image, ImageSource, Layout, Margin, Response, RichText, Rounding,
    Sense, Stroke, TextEdit, Ui, Vec2, WidgetText,
};
use std::sync::Arc;

use super::theme::{medium, palette, semibold, Palette};

pub const PILL: f32 = 999.0;

/// Иконки из макета (контурные, белые — красятся через tint).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Alert,
    Users,
    Radio,
    Database,
    Settings,
    Search,
    Image,
}

impl Icon {
    fn source(self) -> ImageSource<'static> {
        match self {
            Icon::Alert => egui::include_image!("../../assets/icons/alert.svg"),
            Icon::Users => egui::include_image!("../../assets/icons/users.svg"),
            Icon::Radio => egui::include_image!("../../assets/icons/radio.svg"),
            Icon::Database => egui::include_image!("../../assets/icons/database.svg"),
            Icon::Settings => egui::include_image!("../../assets/icons/settings.svg"),
            Icon::Search => egui::include_image!("../../assets/icons/search.svg"),
            Icon::Image => egui::include_image!("../../assets/icons/image.svg"),
        }
    }
}

pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    ui.add(Image::new(icon.source()).fit_to_exact_size(Vec2::splat(size)).tint(color))
}

/// Логотип (тёмные детали перекрашены под тему).
pub fn logo(ui: &mut Ui, size: f32) -> Response {
    let source = if palette(ui.ctx()).dark {
        egui::include_image!("../../assets/logo_dark.svg")
    } else {
        egui::include_image!("../../assets/logo_light.svg")
    };
    ui.add(Image::new(source).fit_to_exact_size(Vec2::splat(size)))
}

/// Текст заданного кегля, начертания и цвета.
pub fn text(s: impl Into<String>, size: f32, family: FontFamily, color: Color32) -> RichText {
    RichText::new(s).font(FontId::new(size, family)).color(color)
}

pub fn title(ui: &mut Ui, s: &str) {
    let p = palette(ui.ctx());
    ui.label(text(s, 24.0, semibold(), p.text));
}

// ---------------------------------------------------------------------------
// Пилюли: чипы и кнопки
// ---------------------------------------------------------------------------

/// Рисует прямоугольник с текстом по центру и возвращает отклик.
#[allow(clippy::too_many_arguments)]
fn pill_widget(
    ui: &mut Ui,
    label: &str,
    font: FontId,
    padding_x: f32,
    height: f32,
    min_width: f32,
    fill: Color32,
    stroke: Stroke,
    fg: Color32,
    enabled: bool,
) -> Response {
    let galley: Arc<Galley> = WidgetText::from(RichText::new(label).font(font).color(fg)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let size = vec2((galley.size().x + padding_x * 2.0).max(min_width), height);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let hover = enabled && response.hovered();
        let fill = if hover && fill != Color32::TRANSPARENT { fill.gamma_multiply(0.92) } else { fill };
        let alpha = if enabled { 1.0 } else { 0.5 };
        ui.painter().rect(rect, Rounding::same(PILL), fill.gamma_multiply(alpha), stroke);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, fg.gamma_multiply(alpha));
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Чип-переключатель (активный — заливка primary, иначе обводка).
pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let p = palette(ui.ctx());
    let (fill, stroke, fg) = if selected {
        (p.primary, Stroke::NONE, p.on_primary)
    } else {
        (p.surface, Stroke::new(1.0f32, p.border), p.text)
    };
    pill_widget(ui, label, FontId::new(14.0, medium()), 16.0, 36.0, 0.0, fill, stroke, fg, true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Outline,
}

/// Кнопка-пилюля: `large` — 48 px (16/24 SemiBold), иначе 40 px (14/20).
pub fn button(ui: &mut Ui, label: &str, kind: ButtonKind, large: bool, enabled: bool) -> Response {
    button_w(ui, label, kind, large, enabled, 0.0)
}

pub fn button_w(ui: &mut Ui, label: &str, kind: ButtonKind, large: bool, enabled: bool, min_width: f32) -> Response {
    let p = palette(ui.ctx());
    let (fill, stroke, fg) = match kind {
        ButtonKind::Primary => (p.primary, Stroke::NONE, p.on_primary),
        ButtonKind::Outline => (Color32::TRANSPARENT, Stroke::new(1.5f32, p.border), p.text),
    };
    let (font, pad, height) = if large {
        (FontId::new(16.0, semibold()), 24.0, 48.0)
    } else {
        (FontId::new(14.0, semibold()), 20.0, 40.0)
    };
    pill_widget(ui, label, font, pad, height, min_width, fill, stroke, fg, enabled)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Danger,
    Warning,
    Neutral,
    Info,
    Success,
}

pub fn tone_colors(p: &Palette, tone: Tone) -> (Color32, Color32) {
    match tone {
        Tone::Danger => (p.danger_container, p.danger),
        Tone::Warning => (p.warning_container, p.warning),
        Tone::Neutral => (p.surface_muted, p.text_secondary),
        Tone::Info => (p.primary_container, p.link),
        Tone::Success => (p.success_container, p.success),
    }
}

/// Бейдж 24 px: «Критично», «ИИ 94%», «Онлайн».
pub fn badge(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    let p = palette(ui.ctx());
    let (bg, fg) = tone_colors(p, tone);
    pill_widget(ui, label, FontId::new(12.0, medium()), 10.0, 24.0, 0.0, bg, Stroke::NONE, fg, false)
}

// ---------------------------------------------------------------------------
// Текст с разделителями вместо «·»
// ---------------------------------------------------------------------------

/// Части строки через тонкую вертикальную линию (1 px, цвет текста 40 %).
pub fn meta_row(ui: &mut Ui, parts: &[&str], size: f32, family: FontFamily, color: Color32) {
    row(ui, size + 4.0, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let divider_h = if size >= 14.0 { 13.0 } else { 11.0 };
        let mut first = true;
        for part in parts.iter().filter(|s| !s.trim().is_empty()) {
            if !first {
                let (rect, _) = ui.allocate_exact_size(vec2(1.0, divider_h), Sense::hover());
                ui.painter().rect_filled(rect, Rounding::ZERO, color.gamma_multiply(0.4));
            }
            first = false;
            ui.label(text(*part, size, family.clone(), color));
        }
    });
}

/// Горизонтальный ряд высотой по содержимому (обычный `horizontal` тянется до 32 px).
pub fn row<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), Layout::left_to_right(Align::Center), add)
        .inner
}

// ---------------------------------------------------------------------------
// Поля ввода и рамки
// ---------------------------------------------------------------------------

/// Поле: подпись 12/16 сверху и рамка 48 px со скруглением 8.
pub fn input(ui: &mut Ui, label: &str, value: &mut String, hint: &str, password: bool) -> Response {
    let p = palette(ui.ctx());
    ui.label(text(label, 12.0, FontFamily::Proportional, p.text_secondary));
    ui.add_space(-2.0);
    input_box(ui, value, hint, password)
}

pub fn input_box(ui: &mut Ui, value: &mut String, hint: &str, password: bool) -> Response {
    let p = palette(ui.ctx());
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    let mut inner = None;
    Frame::none()
        .fill(p.surface)
        .stroke(if focused { Stroke::new(2.0f32, p.primary) } else { Stroke::new(1.0f32, p.border) })
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(16.0, 14.0))
        .show(ui, |ui| {
            inner = Some(
                ui.add(
                    TextEdit::singleline(value)
                        .id(id)
                        .password(password)
                        .frame(false)
                        .hint_text(RichText::new(hint).color(p.text_tertiary))
                        .font(FontId::new(14.0, FontFamily::Proportional))
                        .text_color(p.text)
                        .desired_width(f32::INFINITY),
                ),
            );
        });
    inner.expect("text edit")
}

/// Рамка поиска на сером фоне с иконкой (верхняя панель).
pub fn search_box(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    let p = palette(ui.ctx());
    let mut out = None;
    Frame::none()
        .fill(p.surface_muted)
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            row(ui, 20.0, |ui| {
                icon(ui, Icon::Search, 18.0, p.text_secondary);
                out = Some(
                    ui.add(
                        TextEdit::singleline(value)
                            .frame(false)
                            .hint_text(RichText::new(hint).color(p.text_tertiary))
                            .font(FontId::new(14.0, FontFamily::Proportional))
                            .text_color(p.text)
                            .desired_width(f32::INFINITY),
                    ),
                );
            });
        });
    out.expect("search edit")
}

/// Карточка с обводкой и скруглением 12.
pub fn card(p: &Palette) -> Frame {
    Frame::none()
        .fill(p.surface)
        .stroke(Stroke::new(1.0f32, p.border))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(24.0))
}

/// Серая плашка (параметры, карточка пользователя).
pub fn muted(p: &Palette, radius: f32) -> Frame {
    Frame::none()
        .fill(p.surface_muted)
        .rounding(Rounding::same(radius))
        .inner_margin(Margin::symmetric(14.0, 10.0))
}

/// Круглый аватар с первой буквой.
pub fn avatar(ui: &mut Ui, name: &str, size: f32) -> Response {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().circle_filled(rect.center(), size / 2.0, p.primary);
    let letter = name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        letter,
        FontId::new(12.0, medium()),
        p.on_primary,
    );
    response
}

/// Плашка «подпись сверху, значение снизу».
pub fn param(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui)) {
    let p = palette(ui.ctx());
    muted(p, 8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(text(label, 12.0, FontFamily::Proportional, p.text_secondary));
        value(ui);
    });
}

/// Заголовок страницы: крупный заголовок + подзаголовок слева, произвольный блок справа.
pub fn page_header(ui: &mut Ui, title_text: &str, subtitle: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    egui::Frame::none().inner_margin(Margin { left: 32.0, right: 32.0, top: 24.0, bottom: 16.0 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                title(ui, title_text);
                subtitle(ui);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), right);
        });
    });
}

/// Сообщение-заглушка внутри области.
pub fn empty_state(ui: &mut Ui, message: &str, loading: bool) {
    let p = palette(ui.ctx());
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        if loading {
            ui.spinner();
        }
        ui.label(text(message, 14.0, FontFamily::Proportional, p.text_secondary));
    });
    ui.add_space(24.0);
}
