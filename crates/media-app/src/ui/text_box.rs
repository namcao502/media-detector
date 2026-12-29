//! A single line to type in.

use eframe::egui::{
    Frame, Id, Margin, Response, Stroke, TextEdit, Ui, ViewportCommand,
    text::{CCursor, CCursorRange},
};

use super::theme::{RADIUS_SMALL, palette};
use super::widgets::text;

pub struct TextBox<'a> {
    pub label: &'a str,
    pub placeholder: &'a str,
    pub is_enabled: bool,
    pub is_bordered: bool,
}

impl<'a> TextBox<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            placeholder: "",
            is_enabled: true,
            is_bordered: true,
        }
    }

    /// For asking about the focus before it is drawn.
    pub fn id(label: &str) -> Id {
        Id::unique(("text box", label))
    }

    pub fn show(&self, ui: &mut Ui, value: &mut String) -> Response {
        let colors = palette(ui);
        let id = Self::id(self.label);
        let frame = if self.is_bordered {
            let has_focus = ui.memory(|memory| memory.has_focus(id));
            let edge = if has_focus {
                colors.accent
            } else {
                colors.border
            };
            Frame::new()
                .fill(colors.input)
                .stroke(Stroke::new(1.0, edge))
                .corner_radius(RADIUS_SMALL)
                .inner_margin(Margin::symmetric(8, 5))
        } else {
            Frame::NONE
        };
        let edit = TextEdit::singleline(value)
            .id(id)
            .font(eframe::egui::FontId::proportional(13.0))
            .hint_text(text(self.placeholder, 13.0, colors.text_muted))
            .frame(frame)
            .desired_width(f32::INFINITY);
        let selected = TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range());
        let response = ui.add_enabled(self.is_enabled, edit);
        // Remembered: egui drops the selection with the focus, which goes to the menu.
        if response.contains_pointer() && ui.input(|input| input.pointer.secondary_pressed()) {
            ui.data_mut(|data| data.insert_temp(id, selected));
        }
        if self.is_enabled {
            menu(&response, value.chars().count());
        }
        response.accessible_name(self.label)
    }
}

/// The window itself does the copying and pasting, into the box that has the focus.
fn menu(response: &Response, length: usize) {
    response.context_menu(|ui| {
        for (name, command) in [
            ("Cut", ViewportCommand::RequestCut),
            ("Copy", ViewportCommand::RequestCopy),
            ("Paste", ViewportCommand::RequestPaste),
        ] {
            if ui.button(name).clicked() {
                response.request_focus();
                let selected = ui.data(|data| data.get_temp::<Option<CCursorRange>>(response.id));
                select(ui, response.id, selected.flatten());
                ui.ctx().send_viewport_cmd(command);
                ui.close();
            }
        }
        if ui.button("Select all").clicked() {
            select_all(ui, response, length);
            ui.close();
        }
    });
}

fn select_all(ui: &Ui, response: &Response, length: usize) {
    response.request_focus();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(length));
    select(ui, response.id, Some(all));
}

fn select(ui: &Ui, id: Id, range: Option<CCursorRange>) {
    let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    state.cursor.set_char_range(range);
    TextEdit::store_state(ui.ctx(), id, state);
}
