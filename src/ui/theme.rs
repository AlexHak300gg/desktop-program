//! Визуальная тема ФиксПро из макета Figma: палитра (светлая/тёмная),
//! шрифт Golos Text и стиль виджетов egui.

use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Rounding, Stroke, TextStyle, Theme};

/// Цвета по ролям — экраны не зависят от выбранной темы.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub background: Color32,
    /// Сайдбар, карточки, поля ввода.
    pub surface: Color32,
    /// Серые плашки: поиск, параметры, шапка таблицы, карточка пользователя.
    pub surface_muted: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub border: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub link: Color32,
    pub primary_container: Color32,
    pub success: Color32,
    pub success_container: Color32,
    pub warning: Color32,
    pub warning_container: Color32,
    pub danger: Color32,
    pub danger_container: Color32,
    pub dark: bool,
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const LIGHT: Palette = Palette {
    background: hex(0xFFFFFF),
    surface: hex(0xFFFFFF),
    surface_muted: hex(0xF4F4F4),
    text: hex(0x2A2D30),
    text_secondary: hex(0x5F6368),
    text_tertiary: hex(0xAEB1B7),
    border: hex(0xE5E7EA),
    primary: hex(0x1DAFF7),
    on_primary: hex(0xFFFFFF),
    link: hex(0x0E8FD0),
    primary_container: hex(0xD6F1FD),
    success: hex(0x2FB671),
    success_container: hex(0xE6F7EE),
    warning: hex(0xFF8A3D),
    warning_container: hex(0xFFF1E6),
    danger: hex(0xE5484D),
    danger_container: hex(0xFDECEC),
    dark: false,
};

pub const DARK: Palette = Palette {
    background: hex(0x101218),
    surface: hex(0x242831),
    surface_muted: hex(0x1A1D25),
    text: hex(0xF2F4F7),
    text_secondary: hex(0xA3A9B3),
    text_tertiary: hex(0x6B7280),
    border: hex(0x2E333D),
    primary: hex(0x1DAFF7),
    on_primary: hex(0xFFFFFF),
    link: hex(0x4FC4FA),
    primary_container: hex(0x12303F),
    success: hex(0x4AD08A),
    success_container: hex(0x123222),
    warning: hex(0xFFA05C),
    warning_container: hex(0x3A2616),
    danger: hex(0xFF6369),
    danger_container: hex(0x3A1A1C),
    dark: true,
};

/// Палитра текущей темы.
pub fn palette(ctx: &egui::Context) -> &'static Palette {
    match ctx.theme() {
        Theme::Dark => &DARK,
        Theme::Light => &LIGHT,
    }
}

/// Режим темы из настроек.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Светлая",
            ThemeMode::Dark => "Тёмная",
            ThemeMode::System => "Системная",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
            ThemeMode::System => "system",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::System,
        }
    }

    pub fn apply(self, ctx: &egui::Context) {
        ctx.set_theme(match self {
            ThemeMode::Light => egui::ThemePreference::Light,
            ThemeMode::Dark => egui::ThemePreference::Dark,
            ThemeMode::System => egui::ThemePreference::System,
        });
    }
}

/// Семейства шрифта Golos Text по начертаниям.
pub fn medium() -> FontFamily {
    FontFamily::Name("golos-medium".into())
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("golos-semibold".into())
}

/// Подключает Golos Text и стили светлой/тёмной темы.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "golos-regular".into(),
        FontData::from_static(include_bytes!("../../assets/fonts/golos_text_regular.ttf")),
    );
    fonts.font_data.insert(
        "golos-medium".into(),
        FontData::from_static(include_bytes!("../../assets/fonts/golos_text_medium.ttf")),
    );
    fonts.font_data.insert(
        "golos-semibold".into(),
        FontData::from_static(include_bytes!("../../assets/fonts/golos_text_semibold.ttf")),
    );
    // Regular — основной пропорциональный; запасные шрифты egui (эмодзи, символы) остаются.
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "golos-regular".into());
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, data) in [("golos-medium", "golos-medium"), ("golos-semibold", "golos-semibold")] {
        let mut chain = vec![data.to_string()];
        chain.extend(fallback.iter().skip(1).cloned());
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }
    ctx.set_fonts(fonts);

    ctx.set_style_of(Theme::Light, style_for(&LIGHT));
    ctx.set_style_of(Theme::Dark, style_for(&DARK));
}

fn style_for(p: &Palette) -> Arc<egui::Style> {
    let mut style = egui::Style::default();
    style.text_styles = [
        (TextStyle::Heading, FontId::new(24.0, semibold())),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, medium())),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(16.0, 8.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.window_margin = Margin::same(16.0);
    style.spacing.menu_margin = Margin::same(8.0);
    style.spacing.scroll.bar_width = 6.0;

    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.background;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.surface; // фон полей ввода
    v.faint_bg_color = p.surface_muted; // полосы таблиц
    v.code_bg_color = p.surface_muted;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.link;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.window_stroke = Stroke::new(1.0f32, p.border);
    v.window_rounding = Rounding::same(12.0);
    v.menu_rounding = Rounding::same(8.0);
    v.window_shadow = egui::epaint::Shadow { offset: egui::vec2(0.0, 6.0), blur: 20.0, spread: 0.0, color: Color32::from_black_alpha(if p.dark { 90 } else { 30 }) };
    v.popup_shadow = v.window_shadow;
    v.selection.bg_fill = p.primary_container;
    v.selection.stroke = Stroke::new(1.0f32, p.link);
    v.striped = false;

    let r = Rounding::same(8.0);
    v.widgets.noninteractive.bg_fill = p.surface;
    v.widgets.noninteractive.weak_bg_fill = p.surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0f32, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0f32, p.text);
    v.widgets.noninteractive.rounding = r;

    v.widgets.inactive.bg_fill = p.border; // рельс слайдера, фон чекбокса
    v.widgets.inactive.weak_bg_fill = p.surface_muted;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0f32, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0f32, p.text);
    v.widgets.inactive.rounding = r;

    v.widgets.hovered.bg_fill = p.surface_muted;
    v.widgets.hovered.weak_bg_fill = p.border;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0f32, p.border);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5f32, p.text);
    v.widgets.hovered.rounding = r;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.surface_muted;
    v.widgets.active.weak_bg_fill = p.border;
    v.widgets.active.bg_stroke = Stroke::new(2.0f32, p.primary);
    v.widgets.active.fg_stroke = Stroke::new(1.5f32, p.text);
    v.widgets.active.rounding = r;
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.active;

    style.visuals = v;
    Arc::new(style)
}
