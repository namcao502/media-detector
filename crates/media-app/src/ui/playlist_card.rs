//! A playlist: one choice for all tracks, one button, and how each track is doing.

use eframe::egui::{Align, Label, Layout, Rect, ScrollArea, Sense, Ui, UiBuilder, vec2};
use media_core::model::{AudioTarget, VideoQuality};

use super::theme::{RADIUS_LARGE, RADIUS_SMALL, palette};
use super::widgets::{
    BUTTON_HEIGHT, PillButton, Progress, Segmented, StatusKind, bold, card, centered_note,
    one_line, right_cell, row, status_icon, text, thin_bar,
};
use crate::playlist::{PlaylistAction, PlaylistSession};
use crate::state::playlist_panel::{Mode, Picker, PlaylistPanel, Track, TrackIcon};

const ROW_HEIGHT: f32 = 24.0;
/// About fifteen rows; fewer when the window is small.
const LIST_HEIGHT: f32 = 360.0;
const STATUS_WIDTH: f32 = 132.0;
/// The scroll bar floats over the right edge of the rows.
const SCROLL_BAR_WIDTH: f32 = 10.0;

const QUALITIES: [(VideoQuality, &str, &str); 3] = [
    (VideoQuality::Q1080, "1080p", "H.264 where available"),
    (VideoQuality::Q720, "720p", "H.264 where available"),
    (
        VideoQuality::Best,
        "Best",
        "Highest resolution; above 1080p older players may not open it",
    ),
];
const SOUNDS: [(AudioTarget, &str, &str); 2] = [
    (AudioTarget::Mp3, "MP3", "Converted to 192 kbps"),
    (AudioTarget::M4a, "M4A", "Original sound, no quality loss"),
];

pub fn show(ui: &mut Ui, playlist: &mut PlaylistSession) -> Option<PlaylistAction> {
    let panel = &mut playlist.panel;
    card(ui, RADIUS_LARGE, |ui| {
        let mut action = header(ui, panel);
        if panel.shows_setup() {
            picker(ui, &mut panel.picker);
            let label = panel.download_label();
            if PillButton::new(&label).primary(true).large().clicked(ui) {
                action = Some(PlaylistAction::Download);
            }
        }
        if panel.shows_progress() {
            Progress {
                is_running: panel.is_running(),
                headline: &panel.headline(),
                percent: panel.overall_percent(),
                percent_text: &format!("{:.0}%", panel.overall_percent()),
                detail: &panel.detail(),
                stalled: &panel.stalled_text(),
            }
            .show(ui);
        }
        if panel.has_summary() {
            action = action.or(summary(ui, panel));
        }
        tracks(ui, panel.tracks());
        action
    })
    .inner
}

fn header(ui: &mut Ui, panel: &PlaylistPanel) -> Option<PlaylistAction> {
    let colors = palette(ui);
    let (_, is_cancelled) = row(
        ui,
        36.0,
        |ui| {
            let cancel = PillButton::new("Cancel").label("Cancel playlist").danger();
            panel.is_running() && cancel.clicked(ui)
        },
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                one_line(ui, bold(panel.title(), 14.0, colors.text));
                one_line(ui, text(panel.count_text(), 11.0, colors.text_muted));
            });
        },
    );
    is_cancelled.then_some(PlaylistAction::Cancel)
}

fn picker(ui: &mut Ui, picker: &mut Picker) {
    let mut kind = usize::from(picker.mode == Mode::Audio);
    Segmented::new("playlist kind", &["Video", "Music"]).show(ui, &mut kind);
    if kind == 0 {
        picker.mode = Mode::Video;
        choice(ui, "playlist quality", &QUALITIES, &mut picker.video);
    } else {
        picker.mode = Mode::Audio;
        choice(ui, "playlist sound", &SOUNDS, &mut picker.audio);
    }
}

/// `offered` is the value, its name, and what to know before picking it.
fn choice<T: Copy + PartialEq>(ui: &mut Ui, id: &str, offered: &[(T, &str, &str)], picked: &mut T) {
    let names: Vec<&str> = offered.iter().map(|(_, name, _)| *name).collect();
    let position = offered.iter().position(|(value, ..)| value == picked);
    let mut index = position.unwrap_or(0);
    Segmented::new(id, &names).show(ui, &mut index);
    let (value, _, note) = offered[index];
    *picked = value;
    centered_note(ui, note);
}

fn summary(ui: &mut Ui, panel: &PlaylistPanel) -> Option<PlaylistAction> {
    let colors = palette(ui);
    let kind = if panel.summary_has_problem() {
        StatusKind::Warn
    } else {
        StatusKind::Check
    };
    let (_, action) = row(
        ui,
        BUTTON_HEIGHT,
        |ui| {
            let restart = PillButton::new(panel.restart_label()).primary(true);
            if restart.clicked(ui) {
                return Some(PlaylistAction::StartAgain);
            }
            let open = PillButton::new("Open Folder").label("Open playlist folder");
            (panel.has_folder() && open.clicked(ui)).then_some(PlaylistAction::OpenFolder)
        },
        |ui| {
            status_icon(ui, kind, 16.0);
            one_line(ui, text(panel.summary_label(), 12.0, colors.text));
        },
    );
    for error in [panel.open_error.as_str(), panel.fatal_error()] {
        if !error.is_empty() {
            let words = text(error, 11.0, colors.error_title);
            ui.add(Label::new(words).wrap().selectable(true));
        }
    }
    action
}

fn tracks(ui: &mut Ui, tracks: &[Track]) {
    // The card has a margin and a border below the list.
    let height = (ui.available_height() - 12.0).clamp(2.0 * ROW_HEIGHT, LIST_HEIGHT);
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("tracks")
        .max_height(height)
        .auto_shrink([false, true])
        .show_rows(ui, ROW_HEIGHT, tracks.len(), |ui, shown| {
            for track in &tracks[shown] {
                track_row(ui, track);
            }
        });
}

fn track_row(ui: &mut Ui, track: &Track) {
    let colors = palette(ui);
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if track.is_active {
        ui.painter().rect_filled(rect, RADIUS_SMALL, colors.fill);
    }
    let inside = Rect::from_min_max(
        rect.min + vec2(4.0, 0.0),
        rect.max - vec2(SCROLL_BAR_WIDTH, 0.0),
    );
    let layout = Layout::right_to_left(Align::Center);
    let mut line = ui.new_child(UiBuilder::new().max_rect(inside).layout(layout));
    line.spacing_mut().item_spacing.x = 6.0;
    right_cell(&mut line, STATUS_WIDTH, |ui| track_status(ui, track));
    line.with_layout(Layout::left_to_right(Align::Center), |ui| {
        status_icon(ui, icon_of(track.icon), 14.0);
        let index = text(track.index.to_string(), 11.0, colors.text_muted);
        right_cell(ui, 30.0, |ui| {
            ui.label(index);
        });
        let name = text(&track.name, 12.0, colors.text_secondary);
        let name = Label::new(name).truncate().show_tooltip_when_elided(false);
        ui.add(name);
    });
    response.on_hover_text(&track.title);
}

/// The bar, or a text in its place.
fn track_status(ui: &mut Ui, track: &Track) {
    let colors = palette(ui);
    let status = track.status();
    if !status.is_empty() {
        let color = if track.phase.is_none() {
            colors.warn_text
        } else {
            colors.text_secondary
        };
        one_line(ui, text(status, 11.0, color));
    } else if track.is_active {
        right_cell(ui, 34.0, |ui| {
            let percent = format!("{:.0}%", track.percent);
            ui.label(text(percent, 11.0, colors.text_muted));
        });
        thin_bar(ui, vec2(80.0, 4.0), track.percent);
    }
}

fn icon_of(icon: TrackIcon) -> StatusKind {
    match icon {
        TrackIcon::Idle => StatusKind::Idle,
        TrackIcon::Active => StatusKind::Active,
        TrackIcon::Warn => StatusKind::Warn,
        TrackIcon::Check => StatusKind::Check,
        TrackIcon::Error => StatusKind::Error,
    }
}
