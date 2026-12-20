//! Playback controller and rich-text editing state for Media and RichTextEditor widgets.

use craftui_core::{Color, PlatformViewId, Point, Rect};
use craftui_text::{RichText, TextEditorState, TextSpan, TextStyle};

/// Media modality rendered by [`WidgetKind::MediaPlayer`](crate::WidgetKind::MediaPlayer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaKind {
    #[default]
    Video,
    Audio,
}

/// Interactive transport state for audio/video playback, optionally paired with a native `PlatformViewId`.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaController {
    pub playing: bool,
    pub muted: bool,
    pub position_secs: f32,
    pub duration_secs: f32,
    pub volume: f32,
    pub platform_view_id: Option<PlatformViewId>,
}

impl Default for MediaController {
    fn default() -> Self {
        Self {
            playing: false,
            muted: false,
            position_secs: 0.0,
            duration_secs: 120.0,
            volume: 1.0,
            platform_view_id: None,
        }
    }
}

impl MediaController {
    pub fn new(duration_secs: f32) -> Self {
        Self {
            duration_secs: duration_secs.max(0.0),
            ..Self::default()
        }
    }

    pub fn with_platform_view(mut self, id: PlatformViewId) -> Self {
        self.platform_view_id = Some(id);
        self
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }

    pub fn seek_fraction(&mut self, frac: f32) {
        let clamped = frac.clamp(0.0, 1.0);
        self.position_secs = self.duration_secs.max(0.0) * clamped;
    }

    pub fn progress_fraction(&self) -> f32 {
        if self.duration_secs <= 0.0 {
            0.0
        } else {
            (self.position_secs / self.duration_secs).clamp(0.0, 1.0)
        }
    }

    pub fn format_timecode(secs: f32) -> String {
        let total = secs.max(0.0).round() as u32;
        format!("{:02}:{:02}", total / 60, total % 60)
    }

    /// Synchronize local transport properties from a platform-native [`craftui_core::MediaPlaybackState`].
    pub fn sync_from_playback_state(&mut self, state: &craftui_core::MediaPlaybackState) {
        self.playing = state.playing;
        self.position_secs = state.position_secs;
        self.duration_secs = state.duration_secs;
        self.volume = state.volume;
        self.muted = state.muted;
    }

    /// Dispatch current transport commands to an active platform-native [`craftui_core::MediaPlaybackBackend`].
    pub fn dispatch_to_backend(&self, backend: &dyn craftui_core::MediaPlaybackBackend) {
        if let Some(id) = self.platform_view_id {
            backend.set_playing(id, self.playing);
            backend.seek(id, self.position_secs);
            backend.set_volume(id, self.volume);
            backend.set_muted(id, self.muted);
        }
    }
}

/// Byte-range formatting override layered over [`RichEditorController::editor`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StyledSpanRange {
    pub start: usize,
    pub end: usize,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub color: Option<Color>,
}

/// Snapshot of `RichEditorController` buffer state (text, cursor, anchor, and styled spans) for undo/redo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichUndoSnapshot {
    pub text: String,
    pub cursor: usize,
    pub anchor: usize,
    pub spans: Vec<StyledSpanRange>,
}

/// Sliced formatted text snippet including styling spans for rich clipboard operations.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormattedClipboard {
    pub text: String,
    pub spans: Vec<StyledSpanRange>,
}

const MAX_RICH_UNDO_HISTORY: usize = 128;

/// Interactive rich-text controller combining cursor/selection editing with styled span runs.
#[derive(Debug, Clone, Default)]
pub struct RichEditorController {
    pub editor: TextEditorState,
    pub active_bold: bool,
    pub active_italic: bool,
    pub active_underline: bool,
    pub span_styles: Vec<StyledSpanRange>,
    pub scroll_y: f32,
    pub needs_caret_reveal: bool,
    pub content_height: f32,
    pub last_cursor: Option<usize>,
    undo_stack: Vec<RichUndoSnapshot>,
    redo_stack: Vec<RichUndoSnapshot>,
}

impl RichEditorController {
    pub fn with_text(text: impl Into<String>) -> Self {
        Self {
            editor: TextEditorState::new(text),
            active_bold: false,
            active_italic: false,
            active_underline: false,
            span_styles: Vec::new(),
            scroll_y: 0.0,
            needs_caret_reveal: true,
            content_height: 0.0,
            last_cursor: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn push_undo(&mut self) {
        self.redo_stack.clear();
        let snap = RichUndoSnapshot {
            text: self.editor.text.clone(),
            cursor: self.editor.cursor,
            anchor: self.editor.anchor,
            spans: self.span_styles.clone(),
        };
        if self.undo_stack.last() == Some(&snap) {
            return;
        }
        if self.undo_stack.len() >= MAX_RICH_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(RichUndoSnapshot {
            text: self.editor.text.clone(),
            cursor: self.editor.cursor,
            anchor: self.editor.anchor,
            spans: self.span_styles.clone(),
        });
        self.editor.text = prev.text;
        self.editor.cursor = self.editor.clamp_boundary(prev.cursor);
        self.editor.anchor = self.editor.clamp_boundary(prev.anchor);
        self.span_styles = prev.spans;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        if self.undo_stack.len() >= MAX_RICH_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(RichUndoSnapshot {
            text: self.editor.text.clone(),
            cursor: self.editor.cursor,
            anchor: self.editor.anchor,
            spans: self.span_styles.clone(),
        });
        self.editor.text = next.text;
        self.editor.cursor = self.editor.clamp_boundary(next.cursor);
        self.editor.anchor = self.editor.clamp_boundary(next.anchor);
        self.span_styles = next.spans;
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Synchronize external signal updates while preserving cursor/selection and span bounds.
    pub fn sync_external(&mut self, next: &str) -> bool {
        if self.editor.text == next {
            return false;
        }
        self.push_undo();
        self.editor.text.clear();
        self.editor.text.push_str(next);
        self.editor.cursor = self.editor.clamp_boundary(self.editor.cursor);
        self.editor.anchor = self.editor.clamp_boundary(self.editor.anchor);
        let max_len = self.editor.text.len();
        self.span_styles.retain_mut(|r| {
            r.start = r.start.min(max_len);
            r.end = r.end.min(max_len);
            r.start < r.end
        });
        true
    }

    pub fn toggle_bold(&mut self) {
        self.active_bold = !self.active_bold;
        let next = self.active_bold;
        self.apply_flag_to_selection(|s| s.bold = Some(next));
    }

    pub fn toggle_italic(&mut self) {
        self.active_italic = !self.active_italic;
        let next = self.active_italic;
        self.apply_flag_to_selection(|s| s.italic = Some(next));
    }

    pub fn toggle_underline(&mut self) {
        self.active_underline = !self.active_underline;
        let next = self.active_underline;
        self.apply_flag_to_selection(|s| s.underline = Some(next));
    }

    fn apply_flag_to_selection(&mut self, set_flag: impl FnOnce(&mut StyledSpanRange)) {
        let Some((s, e)) = self.editor.selection_range() else {
            return;
        };
        if s >= e {
            return;
        }
        self.push_undo();
        let mut range = StyledSpanRange {
            start: s,
            end: e,
            ..StyledSpanRange::default()
        };
        set_flag(&mut range);
        self.span_styles.push(range);
    }

    /// Apply an arbitrary style range directly with undo tracking.
    pub fn apply_span_range(&mut self, range: StyledSpanRange) {
        if range.start >= range.end || range.start >= self.editor.text.len() {
            return;
        }
        self.push_undo();
        self.span_styles.push(range);
    }

    /// Return the formatted snippet for the current selection, if any.
    pub fn copy_selection(&self) -> Option<FormattedClipboard> {
        let (s, e) = self.editor.selection_range()?;
        if s >= e || s >= self.editor.text.len() {
            return None;
        }
        let end = e.min(self.editor.text.len());
        let text = self.editor.text[s..end].to_string();
        let mut spans = Vec::new();
        for span in &self.span_styles {
            let sp_start = span.start.max(s).min(end);
            let sp_end = span.end.max(s).min(end);
            if sp_start < sp_end {
                spans.push(StyledSpanRange {
                    start: sp_start - s,
                    end: sp_end - s,
                    bold: span.bold,
                    italic: span.italic,
                    underline: span.underline,
                    color: span.color,
                });
            }
        }
        Some(FormattedClipboard { text, spans })
    }

    /// Cut current selection: copy formatted snippet, delete selection, and record undo.
    pub fn cut_selection(&mut self) -> Option<FormattedClipboard> {
        let clip = self.copy_selection()?;
        self.push_undo();
        let (s, e) = self.editor.selection_range()?;
        let removed = e.saturating_sub(s);
        self.editor.delete_selection();
        self.apply_edit_range(s, removed, 0);
        Some(clip)
    }

    /// Paste formatted snippet at the current caret/selection.
    pub fn insert_formatted(&mut self, clip: &FormattedClipboard) {
        if clip.text.is_empty() {
            return;
        }
        self.push_undo();
        let prev_sel = self.editor.selection_range();
        let insert_pos = prev_sel.map(|(s, _)| s).unwrap_or(self.editor.cursor);
        let removed_len = prev_sel.map(|(s, e)| e.saturating_sub(s)).unwrap_or(0);
        self.editor.insert_str(&clip.text);
        self.apply_edit_range(insert_pos, removed_len, clip.text.len());
        for span in &clip.spans {
            self.span_styles.push(StyledSpanRange {
                start: insert_pos + span.start,
                end: insert_pos + span.end,
                bold: span.bold,
                italic: span.italic,
                underline: span.underline,
                color: span.color,
            });
        }
    }

    /// Word-jump delete backward with undo support.
    pub fn delete_word_backward(&mut self) {
        if self.editor.selection_range().is_some() {
            self.backspace();
            return;
        }
        let cur = self.editor.clamp_boundary(self.editor.cursor);
        if cur == 0 {
            return;
        }
        self.push_undo();
        let prev_len = self.editor.text.len();
        self.editor.delete_word_backward();
        let removed_len = prev_len.saturating_sub(self.editor.text.len());
        self.apply_edit_range(self.editor.cursor, removed_len, 0);
    }

    /// Word-jump delete forward with undo support.
    pub fn delete_word_forward(&mut self) {
        if self.editor.selection_range().is_some() {
            self.delete_forward();
            return;
        }
        let cur = self.editor.clamp_boundary(self.editor.cursor);
        if cur >= self.editor.text.len() {
            return;
        }
        self.push_undo();
        let prev_len = self.editor.text.len();
        self.editor.delete_word_forward();
        let removed_len = prev_len.saturating_sub(self.editor.text.len());
        self.apply_edit_range(cur, removed_len, 0);
    }

    /// Clamp vertical viewport scroll within `[0, (content_height - viewport_height).max(0.0)]`.
    pub fn clamp_scroll(&mut self, content_height: f32, viewport_height: f32) {
        let max_scroll = (content_height - viewport_height).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);
    }

    /// Ensure cursor rectangle is visible in the scrollable viewport.
    pub fn ensure_cursor_visible(&mut self, cursor_rect: Rect, viewport_height: f32) {
        if cursor_rect.y < self.scroll_y {
            self.scroll_y = cursor_rect.y.max(0.0);
        } else if cursor_rect.max_y() > self.scroll_y + viewport_height {
            self.scroll_y = (cursor_rect.max_y() - viewport_height).max(0.0);
        }
    }

    /// Insert `txt` at the current caret/selection and stamp active formatting when enabled.
    pub fn insert_str(&mut self, txt: &str) {
        if txt.is_empty() {
            return;
        }
        self.push_undo();
        let prev_sel = self.editor.selection_range();
        let insert_pos = prev_sel.map(|(s, _)| s).unwrap_or(self.editor.cursor);
        let removed_len = prev_sel.map(|(s, e)| e.saturating_sub(s)).unwrap_or(0);
        self.editor.insert_str(txt);
        self.apply_edit_range(insert_pos, removed_len, txt.len());
        if self.active_bold || self.active_italic || self.active_underline {
            self.span_styles.push(StyledSpanRange {
                start: insert_pos,
                end: insert_pos + txt.len(),
                bold: self.active_bold.then_some(true),
                italic: self.active_italic.then_some(true),
                underline: self.active_underline.then_some(true),
                color: None,
            });
        }
    }

    /// Delete backward (selected range or char before caret) and keep span intervals aligned.
    pub fn backspace(&mut self) {
        let (edit_start, removed_len) = if let Some((s, e)) = self.editor.selection_range() {
            (s, e.saturating_sub(s))
        } else if self.editor.cursor > 0 {
            let cur = self.editor.cursor;
            let prev_start = self.editor.text[..cur]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(0);
            (prev_start, cur - prev_start)
        } else {
            return;
        };
        self.push_undo();
        self.editor.backspace();
        self.apply_edit_range(edit_start, removed_len, 0);
    }

    /// Delete forward (selected range or char after caret) and keep span intervals aligned.
    pub fn delete_forward(&mut self) {
        let (edit_start, removed_len) = if let Some((s, e)) = self.editor.selection_range() {
            (s, e.saturating_sub(s))
        } else if self.editor.cursor < self.editor.text.len() {
            let cur = self.editor.cursor;
            let next_len = self.editor.text[cur..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0);
            (cur, next_len)
        } else {
            return;
        };
        self.push_undo();
        self.editor.delete_forward();
        self.apply_edit_range(edit_start, removed_len, 0);
    }

    /// Rebase existing [`StyledSpanRange`] byte offsets cleanly across an edit of `[start, start + removed_len) -> inserted_len`.
    pub fn apply_edit_range(&mut self, start: usize, removed_len: usize, inserted_len: usize) {
        let del_end = start + removed_len;
        let max_len = self.editor.text.len();
        let shift_boundary = |idx: usize, is_end: bool| -> usize {
            if removed_len == 0 {
                if (!is_end && idx >= start) || (is_end && idx > start) {
                    idx.saturating_add(inserted_len)
                } else {
                    idx
                }
            } else if idx <= start {
                idx
            } else if idx < del_end || (is_end && idx == del_end) {
                start
            } else {
                idx - removed_len + inserted_len
            }
        };

        self.span_styles.retain_mut(|r| {
            r.start = shift_boundary(r.start, false).min(max_len);
            r.end = shift_boundary(r.end, true).min(max_len);
            r.start < r.end
        });
    }

    /// Flatten the plain text + overlaid [`StyledSpanRange`] entries into a [`RichText`] paragraph.
    pub fn to_rich_text(&self, base_style: &TextStyle) -> RichText {
        let text = &self.editor.text;
        if text.is_empty() {
            return RichText::new();
        }
        if self.span_styles.is_empty() {
            return RichText::from_spans([TextSpan::new(text.clone(), base_style.clone())])
                .with_align(base_style.align);
        }

        let mut boundaries = vec![0usize, text.len()];
        for r in &self.span_styles {
            let s = r.start.min(text.len());
            let e = r.end.min(text.len());
            if s < e && text.is_char_boundary(s) && text.is_char_boundary(e) {
                boundaries.push(s);
                boundaries.push(e);
            }
        }
        boundaries.sort_unstable();
        boundaries.dedup();

        let mut spans = Vec::new();
        for win in boundaries.windows(2) {
            let (a, b) = (win[0], win[1]);
            if a >= b {
                continue;
            }
            let mut st = base_style.clone();
            for r in &self.span_styles {
                if r.start <= a && r.end >= b {
                    if let Some(bold) = r.bold {
                        st = st.with_weight(if bold { 700.0 } else { base_style.font_weight });
                    }
                    if let Some(italic) = r.italic {
                        st = st.with_italic(italic);
                    }
                    if let Some(underline) = r.underline {
                        st = st.with_underline(underline);
                    }
                    if let Some(c) = r.color {
                        st = st.with_color(c);
                    }
                }
            }
            spans.push(TextSpan::new(&text[a..b], st));
        }

        RichText::from_spans(spans).with_align(base_style.align)
    }
}

/// Geometry breakdown for `MediaPlayer` controls (`(surface, play_btn, scrub, mute_btn, show_time)`).
pub fn media_control_rects(rect: Rect, kind: MediaKind) -> (Rect, Rect, Rect, Rect, bool) {
    let bar_h = 36.0;
    let bar = match kind {
        MediaKind::Video => Rect::new(
            rect.x,
            (rect.max_y() - bar_h).max(rect.y),
            rect.width,
            bar_h.min(rect.height),
        ),
        MediaKind::Audio => rect,
    };
    let surface = match kind {
        MediaKind::Video => Rect::new(rect.x, rect.y, rect.width, (rect.height - bar_h).max(0.0)),
        MediaKind::Audio => Rect::ZERO,
    };
    let play_btn = Rect::new(bar.x + 8.0, bar.y + (bar.height - 26.0) * 0.5, 28.0, 26.0);
    let mute_btn = Rect::new(
        (bar.max_x() - 36.0).max(play_btn.max_x() + 6.0),
        bar.y + (bar.height - 26.0) * 0.5,
        28.0,
        26.0,
    );
    let show_time = bar.width >= 220.0;
    let time_reserve = if show_time { 78.0 } else { 8.0 };
    let scrub_x = play_btn.max_x() + 8.0;
    let scrub_max = (mute_btn.x - time_reserve).max(scrub_x);
    let scrub_w = (scrub_max - scrub_x).max(0.0);
    let scrub = Rect::new(scrub_x, bar.y + (bar.height - 8.0) * 0.5, scrub_w, 8.0);
    (surface, play_btn, scrub, mute_btn, show_time)
}

/// Geometry breakdown for `RichTextEditor` toolbar pills (`B`, `I`, `U`) and inner text area.
pub fn rich_editor_layout(rect: Rect) -> ([Rect; 3], Rect) {
    let tb_h = 32.0;
    let btn_w = 28.0;
    let y = rect.y + 4.0;
    let btns = [
        Rect::new(rect.x + 8.0, y, btn_w, 24.0),
        Rect::new(rect.x + 8.0 + 34.0, y, btn_w, 24.0),
        Rect::new(rect.x + 8.0 + 68.0, y, btn_w, 24.0),
    ];
    let text_rect = Rect::new(
        rect.x + 10.0,
        rect.y + tb_h + 6.0,
        (rect.width - 20.0).max(20.0),
        (rect.height - tb_h - 12.0).max(20.0),
    );
    (btns, text_rect)
}

/// Convenience helper for hit-testing toolbar button `0 = B, 1 = I, 2 = U`.
pub(crate) fn rich_editor_hit_toolbar(rect: Rect, pos: Point) -> Option<usize> {
    let (btns, _) = rich_editor_layout(rect);
    btns.iter().position(|r| r.contains(pos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_controller_and_rich_editor_state_work() {
        let mut media = MediaController::new(200.0);
        assert!(!media.playing);
        media.toggle_play();
        assert!(media.playing);
        media.seek_fraction(0.25);
        assert_eq!(media.position_secs, 50.0);
        assert_eq!(
            MediaController::format_timecode(media.position_secs),
            "00:50"
        );

        let mock_backend = craftui_core::MockMediaPlaybackBackend::new();
        let pv_id = craftui_core::MediaPlaybackBackend::open_player(
            &mock_backend,
            "https://craftui.dev/video.mp4",
            true,
        )
        .expect("must open player");
        let mut media_pv = MediaController::new(120.0).with_platform_view(pv_id);
        media_pv.seek_fraction(0.5);
        media_pv.dispatch_to_backend(&mock_backend);
        let state = craftui_core::MediaPlaybackBackend::get_state(&mock_backend, pv_id)
            .expect("must get state");
        assert_eq!(state.position_secs, 60.0);
        media_pv.sync_from_playback_state(&craftui_core::MediaPlaybackState {
            playing: true,
            position_secs: 75.0,
            duration_secs: 150.0,
            duration_known: true,
            buffering: false,
            error: None,
            volume: 0.8,
            muted: false,
        });
        assert_eq!(media_pv.position_secs, 75.0);
        assert_eq!(media_pv.duration_secs, 150.0);
        assert_eq!(media_pv.volume, 0.8);

        let mut rich = RichEditorController::with_text("Hello ");
        rich.toggle_bold();
        rich.insert_str("CraftUI");
        assert_eq!(rich.editor.text, "Hello CraftUI");
        rich.toggle_bold(); // Disable bold before typing unformatted suffix
        rich.insert_str("!");
        let rt = rich.to_rich_text(&TextStyle::default());
        assert_eq!(rt.plain_text(), "Hello CraftUI!");
        assert_eq!(rt.spans.len(), 3);
        assert_eq!(rt.spans[1].style.font_weight, 700.0);
        assert_eq!(
            rt.spans[2].style.font_weight,
            TextStyle::default().font_weight
        );

        // Toggle bold OFF across selected range `[6, 13)`
        rich.editor.set_cursor_at(6, false);
        rich.editor.set_cursor_at(13, true);
        rich.active_bold = true;
        rich.toggle_bold();
        let rt2 = rich.to_rich_text(&TextStyle::default());
        assert!(rt2.spans.iter().all(|s| s.style.font_weight < 700.0));

        // Undo toggle bold
        assert!(rich.can_undo());
        assert!(rich.undo());
        let rt3 = rich.to_rich_text(&TextStyle::default());
        assert_eq!(rt3.spans[1].style.font_weight, 700.0);

        // Redo toggle bold
        assert!(rich.can_redo());
        assert!(rich.redo());
        let rt4 = rich.to_rich_text(&TextStyle::default());
        assert!(rt4.spans.iter().all(|s| s.style.font_weight < 700.0));
    }

    #[test]
    fn rich_editor_clipboard_and_word_nav_work() {
        let mut rich = RichEditorController::with_text("Rust Framework UI");
        // Apply italic on "Framework" [5..14]
        rich.editor.set_cursor_at(5, false);
        rich.editor.set_cursor_at(14, true);
        rich.toggle_italic();

        // Copy formatted snippet
        let clip = rich.copy_selection().expect("must copy selection");
        assert_eq!(clip.text, "Framework");
        assert_eq!(clip.spans.len(), 1);
        assert_eq!(clip.spans[0].start, 0);
        assert_eq!(clip.spans[0].end, 9);
        assert_eq!(clip.spans[0].italic, Some(true));

        // Cut selection
        let cut = rich.cut_selection().expect("must cut selection");
        assert_eq!(cut.text, "Framework");
        assert_eq!(rich.editor.text, "Rust  UI");

        // Undo cut
        rich.undo();
        assert_eq!(rich.editor.text, "Rust Framework UI");

        // Paste formatted snippet into a new controller
        let mut target = RichEditorController::with_text("Hello: ");
        target.insert_formatted(&clip);
        assert_eq!(target.editor.text, "Hello: Framework");
        let rt = target.to_rich_text(&TextStyle::default());
        assert!(
            rt.spans
                .iter()
                .any(|s| s.text == "Framework" && s.style.italic)
        );

        // Word delete backward & forward
        target.delete_word_backward();
        assert_eq!(target.editor.text, "Hello: ");
        target.undo();
        assert_eq!(target.editor.text, "Hello: Framework");

        // Viewport scrolling
        target.clamp_scroll(300.0, 100.0);
        assert_eq!(target.scroll_y, 0.0);
        target.ensure_cursor_visible(Rect::new(0.0, 150.0, 10.0, 20.0), 100.0);
        assert!(target.scroll_y > 0.0);
    }
}
