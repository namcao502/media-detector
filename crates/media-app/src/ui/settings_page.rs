//! Everything that is set once and then left alone.

use eframe::egui::{Label, ScrollArea, Ui};
use media_core::storage::output_paths;
use media_core::storage::settings::Theme;

use super::theme::palette;
use super::widgets::{
    BUTTON_HEIGHT, PillButton, Segmented, one_line, page_header, row, section, section_label, text,
};
use super::{page, status_card};
use crate::app::{App, Pick};
use crate::state::playlist_panel::{CONCURRENCY_CHOICES, nearest_concurrency};

const THEMES: [(Theme, &str); 3] = [
    (Theme::System, "System"),
    (Theme::Light, "Light"),
    (Theme::Dark, "Dark"),
];

pub fn show(ui: &mut Ui, app: &mut App) {
    page(ui, |ui| {
        if page_header(ui, "Settings") {
            app.go_back();
        }
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section(ui, "Save to", |ui| save_to(ui, app));
                section(ui, "Downloads", |ui| downloads(ui, app));
                section(ui, "Appearance", |ui| appearance(ui, app));
                section_label(ui, "Dependencies");
                status_card::show(ui, app);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let fix = ui.add(PillButton::new("Fix metadata")).on_hover_text(
                        "Rewrite the title/artist tag on an already-downloaded file",
                    );
                    if fix.clicked() {
                        app.open_metadata();
                    }
                    if PillButton::new("About").clicked(ui) {
                        app.open_about();
                    }
                });
            });
    });
}

fn save_to(ui: &mut Ui, app: &mut App) {
    let colors = palette(ui);
    let (_, [is_reset, is_opened, is_browsed]) = row(
        ui,
        BUTTON_HEIGHT,
        |ui| ["Reset", "Open", "Browse"].map(|name| PillButton::new(name).clicked(ui)),
        |ui| one_line(ui, text(&app.output_dir, 12.0, colors.text)),
    );
    if is_reset {
        app.choose_output_dir(&output_paths::default_dir());
    }
    if is_opened {
        app.open_output_dir();
    }
    if is_browsed {
        app.pick = Some(Pick::OutputDir);
    }
    if !app.open_error.is_empty() {
        let words = text(&app.open_error, 11.0, colors.error_text);
        ui.add(Label::new(words).wrap().selectable(true));
    }
}

fn downloads(ui: &mut Ui, app: &mut App) {
    let mut clean = app.settings.get().clean_names;
    if ui.checkbox(&mut clean, "Clean names").changed() {
        app.set_clean_names(clean);
    }
    let shown = nearest_concurrency(app.settings.get().playlist_concurrency);
    let position = CONCURRENCY_CHOICES.iter().position(|c| *c == shown);
    let mut picked = position.unwrap_or(0);
    let names = CONCURRENCY_CHOICES.map(|choice| choice.to_string());
    let names = names.each_ref().map(String::as_str);
    let color = palette(ui).text;
    let (_, is_changed) = row(
        ui,
        32.0,
        |ui| {
            let choices = Segmented {
                label_suffix: " at once",
                fills: false,
                ..Segmented::new("concurrency", &names)
            };
            choices.show(ui, &mut picked)
        },
        |ui| one_line(ui, text("Playlist tracks at once", 12.0, color)),
    );
    if is_changed {
        app.pick_concurrency(CONCURRENCY_CHOICES[picked]);
    }
}

fn appearance(ui: &mut Ui, app: &mut App) {
    let current = app.settings.get().theme;
    let position = THEMES.iter().position(|(theme, _)| *theme == current);
    let mut picked = position.unwrap_or(0);
    let names = THEMES.map(|(_, name)| name);
    if Segmented::new("theme", &names).show(ui, &mut picked) {
        app.pick_theme(THEMES[picked].0);
    }
}
