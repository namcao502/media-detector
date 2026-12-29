//! One video: its name, one choice of quality, one button.

use eframe::egui::{
    Align, Image, Key, Label, Layout, Rect, Sense, TextureHandle, Ui, Vec2, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};

use super::format_list::{self, outcome};
use super::text_box::TextBox;
use super::theme::{self, RADIUS_LARGE, RADIUS_SMALL, palette};
use super::widgets::{PillButton, Segmented, bold, card, centered_note, one_line, text};
use crate::state::file_name::FileName;
use crate::video::{At, VideoAction, VideoSession};

const PICTURE: Vec2 = vec2(128.0, 72.0);

pub fn show(ui: &mut Ui, video: &mut VideoSession) -> Option<VideoAction> {
    let mut action = card(ui, RADIUS_LARGE, |ui| {
        header(ui, video);
        let mut kind = usize::from(video.is_audio);
        Segmented::new("kind", &["Video", "Music"]).show(ui, &mut kind);
        video.is_audio = kind == 1;
        picked_format(ui, video)
    })
    .inner;

    let (is_audio, tab) = (video.is_audio, video.tab());
    if tab.slots.len() > tab.picks.options.len() {
        let of = if is_audio { "music" } else { "video" };
        let label = if video.shows_all {
            "Hide the full list".to_owned()
        } else {
            format!("All {} {of} formats", tab.slots.len())
        };
        let is_clicked = ui.vertical_centered(|ui| PillButton::new(&label).clicked(ui));
        if video.shows_all {
            action = action.or(format_list::show(ui, tab, is_audio));
        }
        if is_clicked.inner {
            video.shows_all = !video.shows_all;
        }
    }
    action
}

fn header(ui: &mut Ui, video: &mut VideoSession) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 3.0);
        picture(ui, video.picture.as_ref());
        ui.vertical(|ui| {
            if video.file_name.is_editing() {
                name_editor(ui, video);
            } else {
                name(ui, video);
            }
        });
    });
}

/// Fills the frame: what does not fit its shape is cut off at the edges.
fn picture(ui: &mut Ui, texture: Option<&TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(PICTURE, Sense::hover());
    let fill = palette(ui).fill;
    ui.painter().rect_filled(rect, RADIUS_SMALL, fill);
    let Some(texture) = texture else { return };
    let size = texture.resolution_vec2();
    let shown = PICTURE * (size / PICTURE).min_elem() / size;
    let part = Rect::from_center_size(pos2(0.5, 0.5), shown);
    Image::from_texture((texture.id(), size))
        .uv(part)
        .corner_radius(RADIUS_SMALL)
        .paint_at(ui, rect);
}

/// The name the file will get, on two lines at most.
fn name(ui: &mut Ui, video: &mut VideoSession) {
    let colors = palette(ui);
    let layout = Layout::right_to_left(Align::Min);
    let size = vec2(ui.available_width(), 0.0);
    let is_editing = ui.allocate_ui_with_layout(size, layout, |ui| {
        let is_clicked = PillButton::icon("\u{e70f}", "Edit file name").clicked(ui);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            let format = TextFormat {
                font_id: theme::semibold(14.0),
                color: colors.text,
                ..TextFormat::default()
            };
            let mut job = LayoutJob::single_section(video.shown_name.clone(), format);
            job.wrap.max_width = ui.available_width();
            job.wrap.max_rows = 2;
            job.wrap.overflow_character = Some('\u{2026}');
            let galley = ui.painter().layout_job(job);
            let heading = Label::new(galley).show_tooltip_when_elided(false);
            ui.add(heading)
                .on_hover_text(format!("On YouTube: {}", video.title));
            one_line(ui, text(&video.channel, 12.0, colors.text_secondary));
        });
        is_clicked
    });
    if is_editing.inner {
        video.change_name(FileName::edit);
        video.draft = video.file_name.draft().to_owned();
        // Drawn by the next frame, which finds the focus already there.
        ui.memory_mut(|memory| memory.request_focus(TextBox::id("New file name")));
    }
}

fn name_editor(ui: &mut Ui, video: &mut VideoSession) {
    let response = TextBox::new("New file name").show(ui, &mut video.draft);
    let is_pressed = |key| ui.input(|input| input.key_pressed(key));
    let is_entered = response.lost_focus() && is_pressed(Key::Enter);
    let is_escaped = is_pressed(Key::Escape);
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let save = PillButton::new("Save")
            .label("Save file name")
            .primary(true);
        let is_saved = save.clicked(ui);
        let is_cancelled = PillButton::new("Cancel")
            .label("Cancel editing")
            .clicked(ui);
        let is_reset = video.file_name.custom().is_some()
            && PillButton::new("Reset")
                .label("Reset to automatic")
                .clicked(ui);
        if is_saved || is_entered {
            let draft = std::mem::take(&mut video.draft);
            video.change_name(|name| name.commit(&draft));
        } else if is_reset {
            video.change_name(|name| {
                name.reset();
                name.cancel_edit();
            });
        } else if is_cancelled || is_escaped {
            video.change_name(FileName::cancel_edit);
        }
    });
}

fn picked_format(ui: &mut Ui, video: &mut VideoSession) -> Option<VideoAction> {
    let is_audio = video.is_audio;
    let tab = video.tab_mut();
    let Some(index) = tab.picked_row() else {
        centered_note(ui, "No formats available");
        return None;
    };
    // Hidden while the picked one downloads, so what is on show is what is running.
    let index = if tab.slots[index].row.is_running() {
        index
    } else {
        let labels: Vec<&str> = tab.picks.options.iter().map(|o| o.label.as_str()).collect();
        let id = if is_audio { "sound" } else { "quality" };
        Segmented::new(id, &labels).show(ui, &mut tab.picks.selected);
        tab.picked_row().unwrap_or(index)
    };
    let slot = &tab.slots[index];
    let (row, choice) = (&slot.row, slot.row.choice());
    if row.is_running() {
        let color = palette(ui).text;
        ui.label(bold(
            format!("{} {}", choice.badge, choice.ext),
            13.0,
            color,
        ));
    } else if !choice.note().is_empty() {
        centered_note(ui, choice.note());
    }

    let at = At { is_audio, index };
    let mut action = outcome(ui, slot, at);
    if row.can_start() {
        let label = row.sized_button_label();
        if PillButton::new(&label).primary(true).large().clicked(ui) {
            action = Some(VideoAction::Download(at));
        }
    } else if row.is_running() {
        let cancel = PillButton::new("Cancel").label("Cancel download");
        if cancel.danger().large().clicked(ui) {
            action = Some(VideoAction::Cancel(at));
        }
    }
    action
}
