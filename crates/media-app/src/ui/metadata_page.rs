//! Fixing the title and artist inside files that are already there.

use eframe::egui::{Label, ScrollArea, Stroke, Ui};

use super::page;
use super::text_box::TextBox;
use super::theme::{RADIUS_MEDIUM, palette};
use super::widgets::{
    BUTTON_HEIGHT, PillButton, card, filled_card, one_line, page_header, row, section_label, text,
};
use crate::app::{App, Pick};
use crate::metadata_fix::{MetadataFix, Outcome};

const ABOUT_FILE: &str = "Rewrites the title/artist embedded in an already-downloaded file, so \
    music apps that read the tag (not the filename) show the right name.";
const ABOUT_FOLDER: &str = "Recomputes the title and artist for every file in one folder from its \
    own current tag. Use this on downloads made before the encoding fix, whose tag was left as \
    the raw YouTube title. Subfolders are not touched.";

pub fn show(ui: &mut Ui, app: &mut App) {
    page(ui, |ui| {
        if page_header(ui, "Fix metadata") {
            app.go_back();
        }
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section_label(ui, "One file");
                one_file(ui, app);
                ui.add_space(4.0);
                section_label(ui, "A whole folder");
                whole_folder(ui, app);
            });
    });
}

fn note(ui: &mut Ui, words: &str) {
    let color = palette(ui).text_secondary;
    ui.add(Label::new(text(words, 11.0, color)).wrap());
}

fn outcome(ui: &mut Ui, outcome: &Outcome) {
    if outcome.text.is_empty() {
        return;
    }
    let colors = palette(ui);
    let color = if outcome.is_error {
        colors.error_text
    } else {
        colors.log_text
    };
    ui.add(
        Label::new(text(&outcome.text, 12.0, color))
            .wrap()
            .selectable(true),
    );
}

fn one_file(ui: &mut Ui, app: &mut App) {
    let fix = &mut app.metadata;
    let (is_choosing, is_saving) = card(ui, RADIUS_MEDIUM, |ui| {
        note(ui, ABOUT_FILE);
        let is_choosing = file_line(ui, fix);
        for (label, value) in [("Title", &mut fix.title), ("Artist", &mut fix.artist)] {
            section_label(ui, label);
            let field = TextBox {
                is_enabled: fix.file.is_some(),
                ..TextBox::new(label)
            };
            field.show(ui, value);
        }
        let can_save = fix.can_save();
        let (_, is_saving) = row(
            ui,
            BUTTON_HEIGHT,
            |ui| {
                let save = PillButton::new("Save").primary(true);
                save.enabled(can_save).clicked(ui)
            },
            |ui| outcome(ui, &fix.outcome),
        );
        (is_choosing, is_saving)
    })
    .inner;
    if is_choosing {
        app.pick = Some(Pick::MetadataFile);
    }
    if is_saving {
        app.save_metadata();
    }
}

fn file_line(ui: &mut Ui, fix: &MetadataFix) -> bool {
    let colors = palette(ui);
    let (_, is_choosing) = row(
        ui,
        BUTTON_HEIGHT,
        |ui| {
            let choose = PillButton::new("Choose file...");
            choose.enabled(!fix.is_busy).clicked(ui)
        },
        |ui| match (&fix.file, fix.file_name()) {
            (Some(path), Some(name)) => {
                let name = Label::new(text(name, 12.0, colors.text)).truncate();
                ui.add(name.show_tooltip_when_elided(false))
                    .on_hover_text(path.display().to_string());
            }
            _ => {
                one_line(ui, text("No file chosen", 12.0, colors.text_muted));
            }
        },
    );
    is_choosing
}

fn whole_folder(ui: &mut Ui, app: &mut App) {
    let is_choosing = card(ui, RADIUS_MEDIUM, |ui| {
        note(ui, ABOUT_FOLDER);
        outcome(ui, &app.metadata.folder_outcome);
        if app.metadata.question.is_some() {
            question(ui, app);
            return false;
        }
        let choose = PillButton::new("Choose folder...");
        choose.enabled(!app.metadata.is_busy).clicked(ui)
    });
    if is_choosing.inner {
        app.pick = Some(Pick::MetadataFolder);
    }
}

fn question(ui: &mut Ui, app: &mut App) {
    let colors = palette(ui);
    let edge = Stroke::new(1.0, colors.warn_border);
    let words = app.metadata.question.as_ref().map(|q| q.text.clone());
    filled_card(ui, RADIUS_MEDIUM, colors.warn_fill, edge, |ui| {
        let words = text(words.unwrap_or_default(), 12.0, colors.text);
        ui.add(Label::new(words).wrap());
        let is_free = !app.metadata.is_busy;
        ui.horizontal(|ui| {
            let ok = PillButton::new("OK").primary(true).enabled(is_free);
            if ok.clicked(ui) {
                app.repair_folder();
            }
            if PillButton::new("Cancel").clicked(ui) {
                app.metadata.question = None;
            }
        });
    });
}
