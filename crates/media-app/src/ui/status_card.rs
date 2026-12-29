//! The state of yt-dlp, and what can be done about a problem with it.

use eframe::egui::{Align, Color32, Frame, Label, Layout, Margin, RichText, ScrollArea, Ui, vec2};
use media_core::tools::rows::{DependencyRow, RowAction, RowState};

use super::theme::{RADIUS_LARGE, RADIUS_MEDIUM, RADIUS_SMALL, palette};
use super::widgets::{PillButton, StatusKind, bold, card, one_line, row, status_icon, text};
use crate::app::App;
use crate::status::Status;

const LOG_HEIGHT: f32 = 144.0;
const BUTTONS_WIDTH: f32 = 110.0;

/// What was pressed in the card.
enum Pressed {
    Recheck,
    Act(RowAction),
    Help(&'static str),
    VendorFolder,
}

pub fn show(ui: &mut Ui, app: &mut App) {
    let status = &mut app.status;
    let pressed = card(ui, RADIUS_LARGE, |ui| {
        let mut pressed = header(ui, status);
        if !status.view.healthy || status.shows_details {
            for dependency in &status.view.rows {
                let clicked = dependency_row(ui, dependency, status);
                pressed = pressed.or(clicked);
            }
        }
        if !status.vendor_error.is_empty() {
            let color = palette(ui).error_text;
            ui.label(text(&status.vendor_error, 11.0, color));
        }
        if !status.log.is_empty() {
            log(ui, &status.log);
        }
        pressed
    });
    match pressed.inner {
        Some(Pressed::Recheck) => app.check_dependencies(true),
        Some(Pressed::Act(action)) => app.run_dependency_action(action),
        Some(Pressed::Help(url)) => app.open_dependency_help(url),
        Some(Pressed::VendorFolder) => app.open_vendor_folder(),
        None => {}
    }
}

fn header(ui: &mut Ui, status: &mut Status) -> Option<Pressed> {
    let colors = palette(ui);
    let (_, is_rechecked) = row(
        ui,
        36.0,
        |ui| {
            if status.view.healthy {
                let more = PillButton::new("...").label("Show dependency details");
                if more.clicked(ui) {
                    status.shows_details = !status.shows_details;
                }
            }
            PillButton::new("Recheck")
                .enabled(!status.is_busy)
                .clicked(ui)
        },
        |ui| {
            status_icon(ui, status.view.icon, 16.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                one_line(ui, bold(&status.view.headline, 13.0, colors.text));
                let known = text(&status.view.subline, 12.0, colors.text_secondary);
                one_line(ui, known);
            });
        },
    );
    is_rechecked.then_some(Pressed::Recheck)
}

struct RowLook {
    icon: StatusKind,
    fill: Color32,
    title: Color32,
    message: Color32,
}

fn look_of(ui: &Ui, state: RowState) -> RowLook {
    let colors = palette(ui);
    match state {
        RowState::Ok => RowLook {
            icon: StatusKind::Check,
            fill: colors.card,
            title: colors.text,
            message: colors.text_secondary,
        },
        RowState::Error => RowLook {
            icon: StatusKind::Error,
            fill: colors.error_fill,
            title: colors.error_title,
            message: colors.error_text,
        },
        RowState::Warn => RowLook {
            icon: StatusKind::Warn,
            fill: colors.warn_fill,
            title: colors.warn_title,
            message: colors.warn_text,
        },
    }
}

fn dependency_row(ui: &mut Ui, dependency: &DependencyRow, status: &Status) -> Option<Pressed> {
    let look = look_of(ui, dependency.state);
    let frame = Frame::new().fill(look.fill).corner_radius(RADIUS_MEDIUM);
    frame
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                status_icon(ui, look.icon, 14.0);
                let has_buttons =
                    dependency.action != RowAction::None || dependency.help_url.is_some();
                let taken = if has_buttons { BUTTONS_WIDTH } else { 0.0 };
                let width = (ui.available_width() - taken).max(0.0);
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    explanation(ui, dependency, status, &look);
                });
                let layout = Layout::top_down_justified(Align::Min);
                ui.with_layout(layout, |ui| buttons(ui, dependency, status.is_busy))
                    .inner
            })
            .inner
        })
        .inner
}

fn explanation(ui: &mut Ui, dependency: &DependencyRow, status: &Status, look: &RowLook) {
    let mut line = |words: RichText| {
        ui.add(Label::new(words).wrap().selectable(true));
    };
    line(bold(dependency.label, 13.0, look.title));
    line(text(&dependency.message, 11.0, look.message));
    let quiet = look.message.gamma_multiply(0.75);
    // Which copy answered: two green rows look identical without it.
    if let Some(path) = &dependency.resolved_from {
        line(text(path.display().to_string(), 10.0, quiet));
    }
    if dependency.help_url.is_some() {
        line(text(&status.vendor_hint, 10.0, quiet));
    }
}

fn buttons(ui: &mut Ui, dependency: &DependencyRow, is_busy: bool) -> Option<Pressed> {
    ui.spacing_mut().item_spacing.y = 4.0;
    let width = BUTTONS_WIDTH - 10.0;
    let mut pressed = None;
    if dependency.action != RowAction::None {
        let act = PillButton::new(dependency.action_label()).primary(true);
        if act.enabled(!is_busy).min_width(width).clicked(ui) {
            pressed = Some(Pressed::Act(dependency.action));
        }
    }
    if let Some(url) = dependency.help_url {
        if PillButton::new("Get it").min_width(width).clicked(ui) {
            pressed = Some(Pressed::Help(url));
        }
        if PillButton::new("Open folder").min_width(width).clicked(ui) {
            pressed = Some(Pressed::VendorFolder);
        }
    }
    pressed
}

/// Follows the newest line.
fn log(ui: &mut Ui, lines: &[String]) {
    let colors = palette(ui);
    let frame = Frame::new()
        .fill(colors.log_fill)
        .corner_radius(RADIUS_SMALL);
    frame.inner_margin(8).show(ui, |ui| {
        let scroll = ScrollArea::vertical().id_salt("log").max_height(LOG_HEIGHT);
        scroll
            .auto_shrink([false, true])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for line in lines {
                    let words = RichText::new(line).monospace().color(colors.log_text);
                    ui.add(Label::new(words).wrap().selectable(true));
                }
            });
    });
}
