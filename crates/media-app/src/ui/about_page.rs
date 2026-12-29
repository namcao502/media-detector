//! Version numbers and the licenses that must be named.

use eframe::egui::{Label, Ui};

use super::page;
use super::theme::{RADIUS_LARGE, palette};
use super::widgets::{PillButton, bold, card, page_header, text};
use crate::app::App;

const LAME_URL: &str = "https://lame.sourceforge.io/";
const LAME: &str = "MP3 files are made with LAME, which is licensed under the LGPL.";

pub fn show(ui: &mut Ui, app: &mut App) {
    page(ui, |ui| {
        if page_header(ui, "About") {
            app.go_back();
        }
        let colors = palette(ui);
        card(ui, RADIUS_LARGE, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.add_space(8.0);
                ui.label(bold("Media Detector", 19.0, colors.text));
                let mut line = |words: &str, color| {
                    ui.add(Label::new(text(words, 12.0, color)).wrap());
                };
                line(
                    concat!("Version ", env!("CARGO_PKG_VERSION")),
                    colors.text_secondary,
                );
                line(&app.status.view.subline, colors.text_secondary);
                line(LAME, colors.text_secondary);
                if !app.link_error.is_empty() {
                    line(&app.link_error, colors.error_text);
                }
                if PillButton::new("LAME website").clicked(ui) {
                    let opened = open::that_detached(LAME_URL);
                    let error = opened.map_err(|error| format!("Could not open the link: {error}"));
                    app.link_error = error.err().unwrap_or_default();
                }
                ui.add_space(8.0);
            });
        });
    });
}
