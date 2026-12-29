//! The small parts every page is made of.

use eframe::egui::{
    Align, Color32, CornerRadius, CursorIcon, Frame, Id, InnerResponse, Label, Layout, Margin,
    Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget, WidgetInfo, pos2,
    vec2,
};

use super::theme::{self, Palette, RADIUS_LARGE, RADIUS_MEDIUM, RADIUS_SMALL, palette};

pub const BUTTON_HEIGHT: f32 = 28.0;
const LARGE_BUTTON_HEIGHT: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Check,
    Error,
    Warn,
    Active,
    Idle,
}

pub fn text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).size(size).color(color)
}

pub fn bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(theme::semibold(size)).color(color)
}

/// One line, cut with an ellipsis; the whole text shows on hover.
pub fn one_line(ui: &mut Ui, text: RichText) -> Response {
    ui.add(Label::new(text).truncate())
}

pub fn centered_note(ui: &mut Ui, note: &str) {
    let color = palette(ui).text_muted;
    ui.vertical_centered(|ui| one_line(ui, text(note, 11.0, color)));
}

/// `right` is laid out first, from the right edge; `left` gets the width that remains.
pub fn row<L, R>(
    ui: &mut Ui,
    height: f32,
    right: impl FnOnce(&mut Ui) -> R,
    left: impl FnOnce(&mut Ui) -> L,
) -> (L, R) {
    let size = vec2(ui.available_width(), height);
    let row = ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        let right = right(ui);
        let rest = Layout::left_to_right(Align::Center);
        (ui.with_layout(rest, left).inner, right)
    });
    row.inner
}

pub fn card<R>(ui: &mut Ui, radius: u8, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let colors = palette(ui);
    let edge = Stroke::new(1.0, colors.border);
    filled_card(ui, radius, colors.card, edge, add)
}

pub fn filled_card<R>(
    ui: &mut Ui,
    radius: u8,
    fill: Color32,
    edge: Stroke,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let frame = Frame::new().fill(fill).stroke(edge).corner_radius(radius);
    frame
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            add(ui)
        })
}

pub fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    section_label(ui, title);
    let content = card(ui, RADIUS_MEDIUM, add).inner;
    ui.add_space(4.0);
    content
}

pub fn section_label(ui: &mut Ui, title: &str) {
    let color = palette(ui).text_muted;
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.label(bold(title, 11.0, color));
    });
    ui.add_space(-4.0);
}

/// A colour alone cannot tell states apart, so each has its own mark.
pub fn status_icon(ui: &mut Ui, kind: StatusKind, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let colors = palette(ui);
    let painter = ui.painter();
    let center = rect.center();
    let unit = size / 16.0;
    let fill = match kind {
        StatusKind::Check => colors.ok,
        StatusKind::Error => colors.error,
        StatusKind::Warn => colors.warn,
        StatusKind::Active => colors.accent,
        StatusKind::Idle => {
            painter.circle_stroke(center, 6.5 * unit, Stroke::new(1.5 * unit, colors.border));
            return;
        }
    };
    painter.circle_filled(center, 8.0 * unit, fill);
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * unit;
    let stroke = Stroke::new(1.8 * unit, Color32::WHITE);
    match kind {
        StatusKind::Check => {
            painter.line(vec![at(4.5, 8.2), at(6.8, 10.5), at(11.5, 5.6)], stroke);
        }
        StatusKind::Error => {
            painter.line_segment([at(5.4, 5.4), at(10.6, 10.6)], stroke);
            painter.line_segment([at(10.6, 5.4), at(5.4, 10.6)], stroke);
        }
        StatusKind::Warn => {
            painter.line_segment([at(8.0, 4.0), at(8.0, 8.8)], stroke);
            painter.circle_filled(at(8.0, 11.4), 1.1 * unit, Color32::WHITE);
        }
        StatusKind::Active => {
            painter.circle_filled(center, 3.0 * unit, Color32::WHITE);
        }
        StatusKind::Idle => {}
    }
}

/// An icon with a text beside it that may take several lines.
pub fn message(ui: &mut Ui, kind: StatusKind, words: &str, color: Color32) {
    ui.horizontal_top(|ui| {
        status_icon(ui, kind, 16.0);
        ui.add(Label::new(text(words, 12.0, color)).wrap().selectable(true));
    });
}

pub fn thin_bar(ui: &mut Ui, size: Vec2, percent: f64) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let radius = size.y / 2.0;
    let colors = palette(ui);
    ui.painter().rect_filled(rect, radius, colors.fill);
    let width = rect.width() * (percent.clamp(0.0, 100.0) / 100.0) as f32;
    if width > 0.0 {
        let done = Rect::from_min_size(rect.min, vec2(width.max(size.y), size.y));
        ui.painter().rect_filled(done, radius, colors.accent);
    }
}

/// The heading over a bar: what is going on, how far it is, and what is known beside it.
pub struct Progress<'a> {
    pub is_running: bool,
    pub headline: &'a str,
    pub percent: f64,
    pub percent_text: &'a str,
    pub detail: &'a str,
    pub stalled: &'a str,
}

impl Progress<'_> {
    pub fn show(&self, ui: &mut Ui) {
        let colors = palette(ui);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let strong = |words: &str| text(words, 12.0, colors.text_secondary);
            row(
                ui,
                16.0,
                |ui| ui.label(strong(self.percent_text)),
                |ui| one_line(ui, strong(self.headline)),
            );
            thin_bar(ui, vec2(ui.available_width(), 6.0), self.percent);
            // Kept while running, so that nothing below it jumps.
            if !self.is_running {
                return;
            }
            row(
                ui,
                15.0,
                |ui| ui.label(text(self.stalled, 11.0, colors.warn_text)),
                |ui| one_line(ui, text(self.detail, 11.0, colors.text_muted)),
            );
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Plain,
    Primary,
    Danger,
}

pub struct PillButton<'a> {
    text: &'a str,
    label: &'a str,
    look: Look,
    is_icon: bool,
    is_large: bool,
    is_enabled: bool,
    min_width: f32,
}

impl<'a> PillButton<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            label: text,
            look: Look::Plain,
            is_icon: false,
            is_large: false,
            is_enabled: true,
            min_width: 0.0,
        }
    }

    /// A glyph of the icon font, named by `label`.
    pub fn icon(glyph: &'a str, label: &'a str) -> Self {
        Self {
            is_icon: true,
            ..Self::new(glyph).label(label)
        }
    }

    /// What a screen reader says, where the text alone is ambiguous.
    pub fn label(self, label: &'a str) -> Self {
        Self { label, ..self }
    }

    pub fn primary(self, is_primary: bool) -> Self {
        let look = if is_primary {
            Look::Primary
        } else {
            Look::Plain
        };
        Self { look, ..self }
    }

    pub fn danger(self) -> Self {
        Self {
            look: Look::Danger,
            ..self
        }
    }

    /// The one main action of a card, as wide as the card.
    pub fn large(self) -> Self {
        Self {
            is_large: true,
            ..self
        }
    }

    pub fn enabled(self, is_enabled: bool) -> Self {
        Self { is_enabled, ..self }
    }

    pub fn min_width(self, min_width: f32) -> Self {
        Self { min_width, ..self }
    }

    pub fn clicked(self, ui: &mut Ui) -> bool {
        ui.add(self).clicked()
    }

    fn colors(&self, colors: &Palette) -> (Color32, Color32) {
        match self.look {
            Look::Plain => (colors.fill, colors.text_secondary),
            Look::Primary => (colors.accent, Color32::WHITE),
            Look::Danger => (colors.fill, colors.error_text),
        }
    }
}

impl Widget for PillButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (fill, ink) = self.colors(palette(ui));
        let font = match (self.is_icon, self.is_large) {
            (true, _) => theme::icons(12.0),
            (false, true) => theme::semibold(14.0),
            (false, false) => theme::semibold(12.0),
        };
        // Coloured when painted: the state is only known after the size.
        let galley = ui
            .painter()
            .layout_no_wrap(self.text.to_owned(), font, Color32::PLACEHOLDER);
        let size = if self.is_large {
            vec2(ui.available_width(), LARGE_BUTTON_HEIGHT)
        } else {
            let width = (galley.size().x + 28.0).max(self.min_width);
            vec2(width, BUTTON_HEIGHT)
        };
        let sense = if self.is_enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, self.is_enabled, self.label));

        let opacity = if !self.is_enabled {
            0.5
        } else if response.is_pointer_button_down_on() {
            0.7
        } else if response.hovered() {
            0.9
        } else {
            1.0
        };
        let painter = ui.painter();
        painter.rect_filled(rect, RADIUS_SMALL, fill.gamma_multiply(opacity));
        let corner = rect.center() - galley.size() / 2.0;
        painter.galley(corner, galley, ink.gamma_multiply(opacity));
        focus_ring(ui, &response, rect.expand(2.0));
        let response = if self.is_enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        };
        if self.is_icon {
            response.on_hover_text(self.label)
        } else {
            response
        }
    }
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect) {
    if response.has_focus() {
        let stroke = Stroke::new(2.0, palette(ui).accent);
        let radius = CornerRadius::same(RADIUS_SMALL + 2);
        ui.painter()
            .rect_stroke(rect, radius, stroke, StrokeKind::Middle);
    }
}

/// One choice out of a few, all in view.
pub struct Segmented<'a> {
    pub id: &'a str,
    pub options: &'a [&'a str],
    /// Ends every accessible label, for options like bare numbers.
    pub label_suffix: &'a str,
    /// Takes the whole width, or only what the options need.
    pub fills: bool,
}

impl<'a> Segmented<'a> {
    pub fn new(id: &'a str, options: &'a [&'a str]) -> Self {
        Self {
            id,
            options,
            label_suffix: "",
            fills: true,
        }
    }

    /// `true` when another option was picked.
    pub fn show(&self, ui: &mut Ui, selected: &mut usize) -> bool {
        const PADDING: f32 = 3.0;
        const GAP: f32 = 2.0;
        let colors = palette(ui);
        let count = self.options.len().max(1) as f32;
        let galleys: Vec<_> = self
            .options
            .iter()
            .map(|option| {
                let font = theme::semibold(12.0);
                ui.painter()
                    .layout_no_wrap((*option).to_owned(), font, Color32::PLACEHOLDER)
            })
            .collect();
        let widest = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
        let around = 2.0 * PADDING + GAP * (count - 1.0);
        let width = if self.fills {
            (ui.available_width() - around) / count
        } else {
            widest + 24.0
        };
        let size = vec2(width * count + around, 32.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, RADIUS_MEDIUM, colors.fill);

        let mut is_changed = false;
        let positions = self.options.iter().zip(galleys).enumerate();
        for (index, (option, galley)) in positions {
            let left = rect.left() + PADDING + index as f32 * (width + GAP);
            let min = pos2(left, rect.top() + PADDING);
            let segment = Rect::from_min_size(min, vec2(width, rect.height() - 2.0 * PADDING));
            let id = Id::unique((self.id, index));
            let response = ui
                .interact(segment, id, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() && *selected != index {
                *selected = index;
                is_changed = true;
            }
            let is_selected = *selected == index;
            response.widget_info(|| {
                let label = format!("{option}{}", self.label_suffix);
                WidgetInfo::selected(Role::RadioButton, true, is_selected, label)
            });
            let ink = if is_selected {
                ui.painter()
                    .rect_filled(segment, RADIUS_MEDIUM - 3, colors.elevated);
                colors.text
            } else {
                colors.text_secondary
            };
            let corner = segment.center() - galley.size() / 2.0;
            ui.painter().galley(corner, galley, ink);
            focus_ring(ui, &response, segment);
        }
        is_changed
    }
}

pub fn chip(ui: &mut Ui, words: &str, fill: Color32, ink: Color32, edge: Color32) {
    let font = theme::semibold(11.0);
    let galley = ui.painter().layout_no_wrap(words.to_owned(), font, ink);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(12.0, 4.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, words));
    let edge = Stroke::new(1.0, edge);
    ui.painter()
        .rect(rect, RADIUS_SMALL, fill, edge, StrokeKind::Inside);
    let corner = rect.center() - galley.size() / 2.0;
    ui.painter().galley(corner, galley, ink);
}

/// A cell of a fixed width, so that a column lines up at its right edge.
pub fn right_cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    let size = vec2(width, ui.available_height());
    let layout = Layout::right_to_left(Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_width(width);
        add(ui);
    });
}

/// The page title, with the way back in front of it.
pub fn page_header(ui: &mut Ui, title: &str) -> bool {
    let color = palette(ui).text;
    ui.horizontal(|ui| {
        let is_clicked = PillButton::icon("\u{e72b}", "Back").clicked(ui);
        ui.add_space(2.0);
        ui.label(bold(title, 16.0, color));
        is_clicked
    })
    .inner
}

pub fn problem_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let colors = palette(ui);
    let edge = Stroke::new(1.0, colors.error_border);
    filled_card(ui, RADIUS_LARGE, colors.error_fill, edge, add).inner
}
