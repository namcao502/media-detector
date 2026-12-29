//! Every format of one kind, each with its own download.

use eframe::egui::{Color32, ScrollArea, Sense, Ui};

use super::theme::{RADIUS_MEDIUM, palette};
use super::widgets::{
    BUTTON_HEIGHT, PillButton, Progress, StatusKind, card, chip, message, one_line, right_cell,
    row, status_icon, text,
};
use crate::state::format_row::RowRun;
use crate::video::{At, Slot, Tab, VideoAction};

const BUTTON_WIDTH: f32 = 88.0;
const SIZE_WIDTH: f32 = 76.0;
/// Some codec names go on for forty characters.
const CODEC_WIDTH: f32 = 130.0;

/// Takes whatever height is left and scrolls inside it.
pub fn show(ui: &mut Ui, tab: &Tab, is_audio: bool) -> Option<VideoAction> {
    let mut action = None;
    ScrollArea::vertical()
        .id_salt(("formats", is_audio))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (index, slot) in tab.slots.iter().enumerate() {
                let clicked = format_row(ui, slot, At { is_audio, index });
                action = action.or(clicked);
            }
        });
    action
}

fn format_row(ui: &mut Ui, slot: &Slot, at: At) -> Option<VideoAction> {
    let colors = palette(ui);
    let choice = slot.row.choice();
    card(ui, RADIUS_MEDIUM, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (_, clicked) = row(
            ui,
            BUTTON_HEIGHT,
            |ui| {
                let clicked = row_button(ui, slot, at);
                right_cell(ui, SIZE_WIDTH, |ui| {
                    ui.label(text(&choice.size, 11.0, colors.text_muted));
                });
                clicked
            },
            |ui| {
                chip(
                    ui,
                    &choice.badge,
                    colors.badge,
                    colors.text_badge,
                    Color32::TRANSPARENT,
                );
                ui.label(text(&choice.ext, 13.0, colors.text));
                ui.scope(|ui| {
                    ui.set_max_width(CODEC_WIDTH);
                    one_line(ui, text(&choice.codec, 11.0, colors.text_muted));
                });
                if let Some(fps) = &choice.fps {
                    ui.label(text(fps, 11.0, colors.text_muted));
                }
                if choice.is_audio && choice.plays_on_iphone {
                    chip(ui, "iPhone", Color32::TRANSPARENT, colors.ok, colors.ok);
                }
            },
        );
        outcome(ui, slot, at).or(clicked)
    })
    .inner
}

fn row_button(ui: &mut Ui, slot: &Slot, at: At) -> Option<VideoAction> {
    if slot.row.is_running() {
        let label = format!("Cancel {}", slot.name);
        let cancel = PillButton::new("Cancel").label(&label).danger();
        let is_clicked = cancel.min_width(BUTTON_WIDTH).clicked(ui);
        return is_clicked.then_some(VideoAction::Cancel(at));
    }
    if slot.row.can_start() {
        let label = format!("Download {}", slot.name);
        let start = PillButton::new(slot.row.button_label()).label(&label);
        let is_clicked = start.min_width(BUTTON_WIDTH).clicked(ui);
        return is_clicked.then_some(VideoAction::Download(at));
    }
    // Keeps the size column where it is once there is nothing to press.
    ui.allocate_exact_size([BUTTON_WIDTH, 1.0].into(), Sense::hover());
    None
}

/// How the download of one format is going, or how it ended.
pub fn outcome(ui: &mut Ui, slot: &Slot, at: At) -> Option<VideoAction> {
    let colors = palette(ui);
    let row_state = &slot.row;
    let mut action = None;
    match row_state.run() {
        RowRun::Idle => {}
        RowRun::Running => {
            let percent = (row_state.percent() * 10.0).round() / 10.0;
            Progress {
                is_running: true,
                headline: &row_state.phase_label(),
                percent,
                percent_text: &format!("{percent}%"),
                detail: row_state.detail(),
                stalled: &row_state.stalled_text(),
            }
            .show(ui);
        }
        RowRun::Saved(_) => {
            let folder = row_state.saved_folder().unwrap_or_default();
            let label = format!("Open folder of {}", slot.name);
            let (_, is_clicked) = row(
                ui,
                BUTTON_HEIGHT,
                |ui| PillButton::new("Open Folder").label(&label).clicked(ui),
                |ui| {
                    status_icon(ui, StatusKind::Check, 16.0);
                    let words = format!("Saved to {folder}");
                    one_line(ui, text(words, 12.0, colors.text_secondary));
                },
            );
            if is_clicked {
                action = Some(VideoAction::OpenFolder(at));
            }
        }
        RowRun::Failed(error) => message(ui, StatusKind::Error, error, colors.error_title),
        RowRun::Cancelled => {
            let words = "Cancelled. Retry continues where it stopped.";
            message(ui, StatusKind::Warn, words, colors.warn_text);
        }
    }
    if !row_state.open_error.is_empty() {
        ui.label(text(&row_state.open_error, 11.0, colors.error_title));
    }
    action
}
