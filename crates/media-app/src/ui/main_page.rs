//! The link box, what was found behind the link, and the folder it goes to.

use eframe::egui::{
    CentralPanel, Frame, Label, Layout, Margin, Panel, Rect, ScrollArea, Stroke, Ui, UiBuilder,
    pos2, vec2,
};

use super::status_card;
use super::text_box::TextBox;
use super::theme::{self, RADIUS_MEDIUM, palette};
use super::widgets::{
    BUTTON_HEIGHT, PillButton, Segmented, StatusKind, bold, filled_card, one_line, problem_card,
    row, status_icon, text,
};
use super::{playlist_card, video_card};
use crate::app::{App, Page, Pick};

const MARGIN: i8 = 16;
/// The heading, the link box and the hint under it, with the gaps between them.
const IDLE_HEIGHT: f32 = 118.0;
const LINK_CARD_HEIGHT: f32 = BUTTON_HEIGHT + 22.0;
/// As wide as the button of one icon.
const GEAR_WIDTH: f32 = 40.0;
/// A longer error scrolls, so that it cannot push the rest off the page.
const ERROR_HEIGHT: f32 = 140.0;

pub fn show(ui: &mut Ui, app: &mut App) {
    let fill = palette(ui).page;
    let frame = Frame::new().fill(fill);
    Panel::bottom("folder")
        .resizable(false)
        .show_separator_line(false)
        .frame(frame.inner_margin(Margin {
            left: MARGIN,
            right: MARGIN,
            top: 10,
            bottom: MARGIN,
        }))
        .show(ui, |ui| folder_bar(ui, app));
    CentralPanel::no_frame()
        .frame(frame.inner_margin(Margin {
            left: MARGIN,
            right: MARGIN,
            top: MARGIN,
            bottom: 0,
        }))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            if app.is_idle() {
                idle(ui, app);
            } else {
                found(ui, app);
            }
        });
}

fn gear(ui: &mut Ui, rect: Rect, app: &mut App) {
    let layout = Layout::right_to_left(eframe::egui::Align::Center);
    let mut corner = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
    if PillButton::icon("\u{e713}", "Settings")
        .min_width(GEAR_WIDTH)
        .clicked(&mut corner)
    {
        app.page = Page::Settings;
    }
}

fn idle(ui: &mut Ui, app: &mut App) {
    let area = ui.max_rect();
    let corner = pos2(area.right() - GEAR_WIDTH, area.top());
    gear(
        ui,
        Rect::from_min_size(corner, vec2(GEAR_WIDTH, BUTTON_HEIGHT)),
        app,
    );
    ui.add_space(((ui.available_height() - IDLE_HEIGHT) / 2.0).max(0.0));
    let color = palette(ui).text;
    ui.vertical_centered(|ui| ui.label(bold("Paste a YouTube link", 20.0, color)));
    link_card(ui, app);
    if !app.status.is_ready {
        hint(ui, &app.status.view.headline);
    }
}

fn hint(ui: &mut Ui, words: &str) {
    let color = palette(ui).text_secondary;
    ui.vertical_centered(|ui| one_line(ui, text(words, 12.0, color)));
}

fn found(ui: &mut Ui, app: &mut App) {
    let top = Rect::from_min_size(
        ui.cursor().min,
        vec2(ui.available_width(), LINK_CARD_HEIGHT),
    );
    let link = top.with_max_x(top.right() - GEAR_WIDTH - 8.0);
    ui.scope_builder(UiBuilder::new().max_rect(link), |ui| link_card(ui, app));
    gear(ui, top.with_min_x(link.right()), app);

    if app.is_detecting {
        hint(ui, "Reading the link...");
    }
    if app.status.has_problem() {
        status_card::show(ui, app);
    }
    if !app.error.is_empty() {
        error_banner(ui, app);
    }
    if app.video.is_some() && app.playlist.is_some() {
        let count = app.playlist.as_ref().map(|list| list.panel.count_text());
        let tracks = format!("Playlist ({})", count.unwrap_or_default());
        let mut shown = usize::from(app.shows_playlist);
        Segmented::new("result", &["This video", &tracks]).show(ui, &mut shown);
        app.shows_playlist = shown == 1;
    }
    let shows_playlist = app.video.is_none() || app.shows_playlist;
    if let Some(video) = app.video.as_mut().filter(|_| !shows_playlist) {
        if let Some(action) = video_card::show(ui, video) {
            app.run_video_action(action);
        }
    } else if let Some(playlist) = &mut app.playlist
        && let Some(action) = playlist_card::show(ui, playlist)
    {
        app.run_playlist_action(action);
    }
}

fn link_card(ui: &mut Ui, app: &mut App) {
    let colors = palette(ui);
    let id = TextBox::id("YouTube link");
    let edge = if ui.memory(|memory| memory.has_focus(id)) {
        Stroke::new(1.5, colors.accent)
    } else {
        Stroke::new(1.0, colors.border)
    };
    let is_ready = app.status.is_ready;
    let word = if app.pastes() { "Paste" } else { "Detect" };
    let is_primary = !app.has_result();
    let can_press = is_ready && !app.is_detecting;
    filled_card(ui, RADIUS_MEDIUM, colors.card, edge, |ui| {
        let ((), is_clicked) = row(
            ui,
            BUTTON_HEIGHT,
            |ui| {
                PillButton::new(word)
                    .primary(is_primary)
                    .enabled(can_press)
                    .min_width(72.0)
                    .clicked(ui)
            },
            |ui| {
                let link = TextBox {
                    placeholder: "Video or playlist",
                    is_enabled: is_ready,
                    is_bordered: false,
                    ..TextBox::new("YouTube link")
                };
                let response = link.show(ui, &mut app.url);
                let is_entered = ui.input(|input| input.key_pressed(eframe::egui::Key::Enter));
                if response.lost_focus() && is_entered && !app.url.trim().is_empty() {
                    app.detect();
                }
            },
        );
        if is_clicked {
            app.paste_or_detect();
        }
    });
}

fn error_banner(ui: &mut Ui, app: &mut App) {
    let color = palette(ui).error_text;
    let is_dismissed = problem_card(ui, |ui| {
        let layout = Layout::right_to_left(eframe::egui::Align::Min);
        let size = vec2(ui.available_width(), BUTTON_HEIGHT);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            let is_dismissed = PillButton::new("Dismiss").clicked(ui);
            ui.with_layout(Layout::left_to_right(eframe::egui::Align::Min), |ui| {
                // In line with the text of the button.
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    status_icon(ui, StatusKind::Error, 16.0);
                });
                let scroll = ScrollArea::vertical().max_height(ERROR_HEIGHT);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    scroll.show(ui, |ui| {
                        let words = text(&app.error, 12.0, color);
                        ui.add(Label::new(words).wrap().selectable(true));
                    });
                });
            });
            is_dismissed
        })
        .inner
    });
    if is_dismissed {
        app.error.clear();
    }
}

fn folder_bar(ui: &mut Ui, app: &mut App) {
    let colors = palette(ui);
    if !app.open_error.is_empty() {
        ui.label(text(&app.open_error, 11.0, colors.error_text));
    }
    let (_, (is_changing, is_opening)) = row(
        ui,
        BUTTON_HEIGHT,
        |ui| {
            let change = PillButton::new("Change").label("Change the download folder");
            let open = PillButton::new("Open").label("Open the download folder");
            (change.clicked(ui), open.clicked(ui))
        },
        |ui| {
            let icon = text("\u{ed25}", 15.0, colors.text_secondary).font(theme::icons(15.0));
            ui.label(icon);
            one_line(ui, text(&app.output_dir, 12.0, colors.text_secondary));
        },
    );
    if is_opening {
        app.open_output_dir();
    }
    if is_changing {
        app.pick = Some(Pick::OutputDir);
    }
}
