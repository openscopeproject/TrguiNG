//! Progress bar rendering ported from the React app's `ProgressBar`
//! component (`components/progressbar.tsx` + `css/progressbar.css`).
//!
//! The bar fills its cell. The filled part keeps the variant color with a
//! white label, the unfilled part is white with a black label; both labels
//! are the same text centered over the whole bar, so the glyphs read
//! continuously across the split at the percent mark (the React component
//! achieves this with two stacked divs and a `clip-path`).

use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Ui};
use egui::epaint::{PathShape, PathStroke, RectShape};

/// Fill color and animation of a bar, from `torrentProgressbarStyle` in
/// `trutil.ts`.
#[derive(Clone, Copy)]
pub struct BarStyle {
    pub fill: Color32,
    pub animate: bool,
}

impl BarStyle {
    pub const DEFAULT_FILL: Color32 = Color32::from_rgb(0x21, 0x7d, 0xe0);
    pub const YELLOW: Color32 = Color32::from_rgb(0xfa, 0xb0, 0x07);
    pub const RED: Color32 = Color32::from_rgb(0xd8, 0x4d, 0x4d);
    pub const GREEN: Color32 = Color32::from_rgb(0x36, 0xa0, 0x49);
    pub const DARK_GREEN: Color32 = Color32::from_rgb(0x0f, 0x6d, 0x20);
    pub const GREY: Color32 = Color32::from_rgb(0x67, 0x72, 0x74);
}

/// Rounded corners of the bar, from the CSS `border-radius: 4px`.
const RADIUS: u8 = 4;

/// Percent as the React component computes it: `floor(1000 * now / max) / 10`.
pub fn percent_of(now: f64, max: f64) -> f64 {
    (1000.0 * now / max).floor() / 10.0
}

/// Label for a percent, as a JS number template prints one: `62.3%`, `100%`.
pub fn percent_label(percent: f64) -> String {
    if (percent * 10.0).round() % 10.0 == 0.0 {
        format!("{}%", percent as i64)
    } else {
        format!("{:.1}%", percent)
    }
}

/// Draw the bar into the rest of the cell. `percent` is 0..=100 (unrounded);
/// `label` overrides the default `"{percent}%"` text; `outline` adds the
/// `white-outline` box shadow of the table bars.
pub fn draw(ui: &mut Ui, percent: f64, label: Option<&str>, style: BarStyle, outline: bool) -> Rect {
    let avail = ui.available_size();
    let font_id = egui::TextStyle::Body.resolve(&ui.style());
    let percent = percent_of(percent.clamp(0.0, 100.0), 100.0);
    let label = label.map(str::to_string).unwrap_or_else(|| percent_label(percent));
    let text_h = {
        let painter = ui.painter();
        painter
            .layout_no_wrap(label.clone(), font_id.clone(), Color32::WHITE)
            .size()
            .y
    };
    // Table rows give the bar the row height; panes without a row constraint
    // fall back to the text height, like the React component's auto-height box.
    let height = if avail.y <= 40.0 { avail.y } else { text_h };
    let (rect, _) = ui.allocate_at_least(egui::vec2(avail.x, height), egui::Sense::hover());
    let painter = ui.painter();

    // Unfilled half: white background.
    painter.add(Shape::Rect(RectShape {
        rect,
        corner_radius: CornerRadius {
            nw: RADIUS,
            ne: RADIUS,
            sw: RADIUS,
            se: RADIUS,
        },
        fill: Color32::WHITE,
        stroke: Stroke::NONE,
        stroke_kind: StrokeKind::Middle,
        round_to_pixels: None,
        blur_width: 0.0,
        brush: None,
        angle: 0.0,
    }));

    let split = rect.min.x + rect.width() * (percent / 100.0) as f32;
    if split > rect.min.x {
        let full = split >= rect.max.x - 0.5;
        // Filled half; right corners square unless the fill reaches the end.
        painter.add(Shape::Rect(RectShape {
            rect: Rect::from_min_max(rect.min, Pos2::new(split, rect.max.y)),
            corner_radius: CornerRadius {
                nw: RADIUS,
                ne: if full { RADIUS } else { 0 },
                sw: RADIUS,
                se: if full { RADIUS } else { 0 },
            },
            fill: style.fill,
            stroke: Stroke::NONE,
            stroke_kind: StrokeKind::Middle,
            round_to_pixels: None,
            blur_width: 0.0,
            brush: None,
            angle: 0.0,
        }));
        if style.animate {
            stripes(painter, rect, split);
        }
    }

    // One centered label in white over the whole bar, then the same label in
    // black clipped to the unfilled part.
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &label,
        font_id.clone(),
        Color32::WHITE,
    );
    let unfilled = Rect::from_min_max(Pos2::new(split, rect.min.y), rect.max);
    if unfilled.width() > 0.0 {
        painter
            .with_clip_rect(unfilled)
            .text(rect.center(), egui::Align2::CENTER_CENTER, &label, font_id, Color32::BLACK);
    }

    if outline {
        painter.add(Shape::Rect(RectShape {
            rect,
            corner_radius: CornerRadius {
                nw: RADIUS,
                ne: RADIUS,
                sw: RADIUS,
                se: RADIUS,
            },
            fill: Color32::TRANSPARENT,
            stroke: Stroke::new(2.0, Color32::WHITE),
            stroke_kind: StrokeKind::Middle,
            round_to_pixels: None,
            blur_width: 0.0,
            brush: None,
            angle: 0.0,
        }));
    }
    rect
}

/// Barberpole stripes of the `animate` variant: 45-degree bands of 15% white,
/// one tile per 1rem, stepped in 20 jumps per second like the CSS animation.
fn stripes(painter: &egui::Painter, rect: Rect, split: f32) {
    let height = rect.height();
    let period = 16.0f32;
    let band = 8.0f32;
    let time = crate::format::now_epoch_millis() as f64 / 1000.0;
    let offset = (((time % 1.0) * 20.0).floor() / 20.0 * period as f64) as f32;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut x = rect.min.x - period - height;
    while x < split {
        shapes.push(Shape::Path(PathShape {
            points: vec![
                Pos2::new(x + offset, rect.min.y),
                Pos2::new(x + offset + band, rect.min.y),
                Pos2::new(x + offset + band + height, rect.max.y),
                Pos2::new(x + offset + height, rect.max.y),
            ],
            closed: true,
            fill: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
            stroke: PathStroke::NONE,
        }));
        x += period;
    }
    let fill_rect = Rect::from_min_max(rect.min, Pos2::new(split, rect.max.y));
    painter.with_clip_rect(fill_rect).add(Shape::Vec(shapes));
}

/// Fill and animation of a torrent's bars, per `torrentProgressbarStyle`
/// in `trutil.ts`.
pub fn torrent_style(t: &crate::torrent::Torrent, data: &crate::app::AppData) -> BarStyle {
    let animate = data.animated_progressbars && (t.rate_download > 0 || t.rate_upload > 0);
    let mut fill = BarStyle::DEFAULT_FILL;
    if data.colorful_progressbars {
        if t.error > 0 || !t.cached_error.is_empty() {
            fill = BarStyle::RED;
        } else if t.status == 0 && t.size_when_done > 0 {
            fill = if t.left_until_done == 0 {
                BarStyle::DARK_GREEN
            } else {
                BarStyle::YELLOW
            };
        } else if t.status == 6 {
            fill = BarStyle::GREEN;
        } else if matches!(t.status, 1 | 3 | 5) {
            fill = BarStyle::GREY;
        }
    }
    BarStyle { fill, animate }
}