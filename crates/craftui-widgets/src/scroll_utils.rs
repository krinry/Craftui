//! 2D scroll axes, interactive scrollbar thumb geometry, and selectable text ranges (`GAP-UI-01`, `GAP-UI-02`).

use craftui_core::{Point, Rect};

/// Enabled scroll axes for 2D `ScrollView` containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScrollAxes {
    pub vertical: bool,
    pub horizontal: bool,
}

impl ScrollAxes {
    pub const VERTICAL: Self = Self {
        vertical: true,
        horizontal: false,
    };
    pub const HORIZONTAL: Self = Self {
        vertical: false,
        horizontal: true,
    };
    pub const BOTH: Self = Self {
        vertical: true,
        horizontal: true,
    };
}

/// Compute the interactive vertical scrollbar thumb rectangle inside `viewport`.
pub fn vertical_scrollbar_thumb(
    viewport: Rect,
    content_height: f32,
    scroll_y: f32,
    thickness: f32,
) -> Option<Rect> {
    if content_height <= viewport.height + 1.0 {
        return None;
    }
    let max_scroll = (content_height - viewport.height).max(1.0);
    let ratio = (viewport.height / content_height).clamp(0.08, 1.0);
    let thumb_h = (viewport.height * ratio).max(20.0);
    let pos_ratio = (scroll_y / max_scroll).clamp(0.0, 1.0);
    let thumb_y = viewport.y + (viewport.height - thumb_h) * pos_ratio;
    Some(Rect::new(
        viewport.max_x() - thickness - 2.0,
        thumb_y,
        thickness,
        thumb_h,
    ))
}

/// Convert a pointer drag delta along a vertical scrollbar track into a clamped scroll offset.
pub fn scroll_offset_from_thumb_drag(
    pointer_delta_y: f32,
    start_offset: f32,
    viewport_height: f32,
    content_height: f32,
    thumb_height: f32,
) -> f32 {
    let max_scroll = (content_height - viewport_height).max(0.0);
    let track_travel = (viewport_height - thumb_height).max(1.0);
    (start_offset + pointer_delta_y * (max_scroll / track_travel)).clamp(0.0, max_scroll)
}

/// Character/byte selection range for selectable static `Text` / `RichText` widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextSelectionRange {
    pub anchor: usize,
    pub focus: usize,
}

impl TextSelectionRange {
    pub fn normalized(self) -> (usize, usize) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.focus
    }

    pub fn slice<'a>(self, text: &'a str) -> &'a str {
        let (a, b) = self.normalized();
        let start = a.min(text.len());
        let end = b.min(text.len());
        let mut s = start;
        while s > 0 && !text.is_char_boundary(s) {
            s -= 1;
        }
        let mut e = end;
        while e < text.len() && !text.is_char_boundary(e) {
            e += 1;
        }
        &text[s..e]
    }
}

/// Clamp a 2D scroll offset against `(content_size - viewport_size)`.
pub fn clamp_scroll_2d(offset: Point, viewport: Rect, content_w: f32, content_h: f32) -> Point {
    Point::new(
        offset.x.clamp(0.0, (content_w - viewport.width).max(0.0)),
        offset.y.clamp(0.0, (content_h - viewport.height).max(0.0)),
    )
}
