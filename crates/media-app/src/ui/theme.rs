//! Colours, fonts and the egui style made from them.

use std::sync::Arc;

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Style,
    TextStyle, Theme, ThemePreference, Ui, Visuals,
};
use media_core::log;
use media_core::storage::settings;

pub const RADIUS_LARGE: u8 = 16;
pub const RADIUS_MEDIUM: u8 = 12;
pub const RADIUS_SMALL: u8 = 8;

const SEMIBOLD: &str = "semibold";
const ICONS: &str = "icons";
const CODE: &str = "code";
const REGULAR: &str = "regular";
/// All part of Windows 10 and 11.
const FONT_FILES: [(&str, &str); 4] = [
    (REGULAR, "segoeui.ttf"),
    (SEMIBOLD, "seguisb.ttf"),
    (ICONS, "segmdl2.ttf"),
    (CODE, "consola.ttf"),
];

pub struct Palette {
    pub page: Color32,
    pub card: Color32,
    pub input: Color32,
    pub fill: Color32,
    pub elevated: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub badge: Color32,
    pub text_badge: Color32,
    pub ok: Color32,
    pub error: Color32,
    pub warn: Color32,
    pub error_fill: Color32,
    pub error_border: Color32,
    pub error_title: Color32,
    pub error_text: Color32,
    pub warn_fill: Color32,
    pub warn_border: Color32,
    pub warn_title: Color32,
    pub warn_text: Color32,
    pub log_fill: Color32,
    pub log_text: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

static LIGHT: Palette = Palette {
    page: rgb(0xf2f2f7),
    card: rgb(0xffffff),
    input: rgb(0xffffff),
    fill: rgb(0xe9e9eb),
    elevated: rgb(0xffffff),
    border: rgb(0xd9d9de),
    text: rgb(0x1c1c1e),
    text_secondary: rgb(0x6c6c70),
    text_muted: rgb(0x8e8e93),
    accent: rgb(0x007aff),
    badge: rgb(0xe5f0ff),
    text_badge: rgb(0x007aff),
    ok: rgb(0x34c759),
    error: rgb(0xff3b30),
    warn: rgb(0xff9500),
    error_fill: rgb(0xfff0ef),
    error_border: rgb(0xffd3d0),
    error_title: rgb(0xb3261e),
    error_text: rgb(0xd70015),
    warn_fill: rgb(0xfff8ef),
    warn_border: rgb(0xffe1b3),
    warn_title: rgb(0x8a5300),
    warn_text: rgb(0xb25e00),
    log_fill: Color32::from_black_alpha(10),
    log_text: rgb(0x248a3d),
};

static DARK: Palette = Palette {
    page: rgb(0x000000),
    card: rgb(0x1c1c1e),
    input: rgb(0x2c2c2e),
    fill: rgb(0x2c2c2e),
    elevated: rgb(0x48484a),
    border: rgb(0x38383a),
    text: rgb(0xffffff),
    text_secondary: rgb(0x98989f),
    text_muted: rgb(0x8e8e93),
    accent: rgb(0x007aff),
    badge: rgb(0x0a2540),
    text_badge: rgb(0x64b5ff),
    ok: rgb(0x30d158),
    error: rgb(0xff453a),
    warn: rgb(0xff9f0a),
    error_fill: rgb(0x2a1513),
    error_border: rgb(0x5c1d18),
    error_title: rgb(0xffb3ae),
    error_text: rgb(0xff453a),
    warn_fill: rgb(0x2a1e0a),
    warn_border: rgb(0x5c3d0f),
    warn_title: rgb(0xffcf80),
    warn_text: rgb(0xff9f0a),
    log_fill: Color32::from_rgba_premultiplied(13, 13, 13, 13),
    log_text: rgb(0x30d158),
};

pub fn palette(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

/// Fonts and both looks; `pick` chooses between them.
pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.style_mut_of(Theme::Light, |style| apply(style, Visuals::light(), &LIGHT));
    ctx.style_mut_of(Theme::Dark, |style| apply(style, Visuals::dark(), &DARK));
}

pub fn pick(ctx: &Context, theme: settings::Theme) {
    ctx.set_theme(match theme {
        settings::Theme::System => ThemePreference::System,
        settings::Theme::Light => ThemePreference::Light,
        settings::Theme::Dark => ThemePreference::Dark,
    });
}

/// Characters these lack come from the other fonts of the system.
fn fonts() -> FontDefinitions {
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
    let mut fonts = FontDefinitions::empty();
    for (name, file) in FONT_FILES {
        match std::fs::read(format!("{windows}\\Fonts\\{file}")) {
            Ok(bytes) => {
                let data = Arc::new(FontData::from_owned(bytes));
                fonts.font_data.insert(name.to_owned(), data);
            }
            Err(error) => log::error("ui", &format!("font {file}: {error}")),
        }
    }
    for (family, name) in [
        (FontFamily::Proportional, REGULAR),
        (FontFamily::Monospace, CODE),
        (FontFamily::Name(SEMIBOLD.into()), SEMIBOLD),
        (FontFamily::Name(ICONS.into()), ICONS),
    ] {
        let loaded = [name, REGULAR].into_iter();
        let loaded = loaded.filter(|name| fonts.font_data.contains_key(*name));
        let names = loaded.map(str::to_owned).collect();
        fonts.families.insert(family, names);
    }
    fonts
}

fn apply(style: &mut Style, visuals: Visuals, colors: &Palette) {
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Body, FontId::proportional(12.0)),
        (TextStyle::Button, FontId::proportional(12.0)),
        (TextStyle::Heading, semibold(16.0)),
        (TextStyle::Monospace, FontId::monospace(11.0)),
    ]
    .into();
    style.spacing.item_spacing = [8.0, 8.0].into();
    style.spacing.interact_size.y = 18.0;
    style.spacing.icon_width = 16.0;
    style.spacing.icon_width_inner = 9.0;
    style.spacing.icon_spacing = 6.0;
    style.spacing.tooltip_width = 420.0;
    style.interaction.selectable_labels = false;

    style.visuals = visuals;
    let visuals = &mut style.visuals;
    visuals.override_text_color = Some(colors.text);
    visuals.panel_fill = colors.page;
    visuals.window_fill = colors.card;
    visuals.window_stroke = Stroke::new(1.0, colors.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.selection.bg_fill = colors.accent.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, colors.accent);
    visuals.text_cursor.stroke = Stroke::new(1.5, colors.accent);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, colors.border);
    for (state, fill, edge) in [
        (&mut widgets.inactive, colors.input, colors.text_muted),
        (&mut widgets.hovered, colors.fill, colors.accent),
        (&mut widgets.active, colors.fill, colors.accent),
    ] {
        state.bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, edge);
        state.fg_stroke = Stroke::new(1.5, colors.text);
        state.corner_radius = CornerRadius::same(4);
        state.expansion = 0.0;
    }
}
