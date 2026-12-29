//! What is drawn, one file per page or card. All state lives in `App`.

pub mod about_page;
pub mod format_list;
pub mod main_page;
pub mod metadata_page;
pub mod playlist_card;
pub mod settings_page;
pub mod status_card;
pub mod text_box;
pub mod theme;
pub mod video_card;
pub mod widgets;

use eframe::egui::{CentralPanel, Frame, Ui};

/// A page of its own, over the whole window.
fn page(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let frame = Frame::new().fill(theme::palette(ui).page).inner_margin(16);
    CentralPanel::no_frame().frame(frame).show(ui, add);
}
