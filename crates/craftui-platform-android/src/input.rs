use craftui_core::{MediaPlaybackBackend, MediaPlaybackState, PlatformViewId};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Embedding strategy for native Android Views (e.g., CameraX / ExoPlayer / WebView)
/// hosted inside CraftUI [`WidgetKind::PlatformView`](craftui_widgets::WidgetKind::PlatformView).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidPlatformViewMode {
    /// Zero-copy Vulkan/GLES `HardwareBuffer` / `SurfaceTexture` external texture composited directly inside Vello.
    ExternalSurfaceTexture { surface_id: u64 },
    /// Transparent `PaintCommand::PlatformViewHole` punch composited over an Android `SurfaceView`.
    HolePunch { view_id: PlatformViewId },
}

/// Bridge trait for importing Android `AHardwareBuffer` / `SurfaceTexture` RGBA frames into CraftUI textures.
pub trait ExternalSurfaceTextureBridge: Send + Sync {
    fn surface_id(&self) -> u64;
    /// Copy or acquire the latest frame dimensions and straight RGBA8 bytes when dirty.
    fn acquire_latest_rgba(&mut self) -> Option<(u32, u32, Vec<u8>)>;
}

#[derive(Debug, Clone)]
struct AndroidPlayer {
    _uri: String,
    state: MediaPlaybackState,
    last_update: std::time::Instant,
}

/// Android ExoPlayer / MediaPlayer backend bridging hardware surface playback.
#[derive(Debug, Default, Clone)]
pub struct AndroidExoPlayerBackend {
    players: Arc<Mutex<HashMap<PlatformViewId, AndroidPlayer>>>,
    next_id: Arc<AtomicUsize>,
    bridge: Option<Arc<crate::services::AndroidBridgeState>>,
}

impl AndroidExoPlayerBackend {
    pub fn new() -> Self {
        Self {
            players: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(AtomicUsize::new(1)),
            bridge: None,
        }
    }

    /// Attach a live [`AndroidBridgeState`] so playback commands dispatch to Android `MediaPlayer`/`ExoPlayer`.
    pub fn with_bridge(bridge: Arc<crate::services::AndroidBridgeState>) -> Self {
        Self {
            players: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(AtomicUsize::new(1)),
            bridge: Some(bridge),
        }
    }
}

impl MediaPlaybackBackend for AndroidExoPlayerBackend {
    fn open_player(&self, uri: &str, autoplay: bool) -> Option<PlatformViewId> {
        if uri.trim().is_empty() {
            return None;
        }
        let raw = self.next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let id = PlatformViewId::from_raw(raw);
        if let Ok(mut map) = self.players.lock() {
            map.insert(
                id,
                AndroidPlayer {
                    _uri: uri.to_string(),
                    state: MediaPlaybackState {
                        playing: autoplay,
                        position_secs: 0.0,
                        duration_secs: 0.0,
                        duration_known: false,
                        buffering: true,
                        error: None,
                        volume: 1.0,
                        muted: false,
                    },
                    last_update: std::time::Instant::now(),
                },
            );
        }
        if let Some(ref bridge) = self.bridge {
            bridge.dispatch_method_channel_async(
                "dev.craftui.media",
                "openPlayer",
                serde_json::json!({ "id": raw, "uri": uri, "autoplay": autoplay }),
            );
        }
        Some(id)
    }

    fn set_playing(&self, id: PlatformViewId, playing: bool) {
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                if player.state.playing != playing {
                    if player.state.playing {
                        let elapsed = player.last_update.elapsed().as_secs_f32();
                        let next = player.state.position_secs + elapsed;
                        player.state.position_secs = if player.state.duration_known {
                            next.min(player.state.duration_secs)
                        } else {
                            next
                        };
                    }
                    player.state.playing = playing;
                    player.last_update = std::time::Instant::now();
                }
            }
        }
        if let Some(ref bridge) = self.bridge {
            bridge.dispatch_method_channel_async(
                "dev.craftui.media",
                "setPlaying",
                serde_json::json!({ "id": id.raw_id(), "playing": playing }),
            );
        }
    }

    fn seek(&self, id: PlatformViewId, position_secs: f32) {
        let mut clamped = position_secs.max(0.0);
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                clamped = if player.state.duration_known {
                    position_secs.clamp(0.0, player.state.duration_secs)
                } else {
                    position_secs.max(0.0)
                };
                player.state.position_secs = clamped;
                player.last_update = std::time::Instant::now();
            }
        }
        if let Some(ref bridge) = self.bridge {
            bridge.dispatch_method_channel_async(
                "dev.craftui.media",
                "seek",
                serde_json::json!({ "id": id.raw_id(), "positionSecs": clamped }),
            );
        }
    }

    fn set_volume(&self, id: PlatformViewId, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                player.state.volume = clamped;
            }
        }
        if let Some(ref bridge) = self.bridge {
            bridge.dispatch_method_channel_async(
                "dev.craftui.media",
                "setVolume",
                serde_json::json!({ "id": id.raw_id(), "volume": clamped }),
            );
        }
    }

    fn set_muted(&self, id: PlatformViewId, muted: bool) {
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                player.state.muted = muted;
            }
        }
        if let Some(ref bridge) = self.bridge {
            bridge.dispatch_method_channel_async(
                "dev.craftui.media",
                "setMuted",
                serde_json::json!({ "id": id.raw_id(), "muted": muted }),
            );
        }
    }

    fn get_state(&self, id: PlatformViewId) -> Option<MediaPlaybackState> {
        let mut map = self.players.lock().ok()?;
        let player = map.get_mut(&id)?;
        if player.state.playing && player.state.duration_known {
            let elapsed = player.last_update.elapsed().as_secs_f32();
            player.state.position_secs =
                (player.state.position_secs + elapsed).min(player.state.duration_secs);
            if player.state.position_secs >= player.state.duration_secs {
                player.state.playing = false;
            }
            player.last_update = std::time::Instant::now();
        }
        Some(player.state.clone())
    }

    fn close_player(&self, id: PlatformViewId) {
        if let Ok(mut map) = self.players.lock() {
            map.remove(&id);
        }
        if let Some(ref bridge) = self.bridge {
            bridge.dispatch_method_channel_async(
                "dev.craftui.media",
                "closePlayer",
                serde_json::json!({ "id": id.raw_id() }),
            );
        }
    }
}

impl AndroidExoPlayerBackend {
    /// Apply real playback telemetry reported by ExoPlayer / `MediaPlayer` callbacks.
    pub fn update_telemetry(
        &self,
        id: PlatformViewId,
        position_secs: f32,
        duration_secs: Option<f32>,
        playing: bool,
        buffering: bool,
        error: Option<String>,
    ) {
        if let Ok(mut map) = self.players.lock()
            && let Some(player) = map.get_mut(&id)
        {
            player.state.position_secs = position_secs.max(0.0);
            if let Some(dur) = duration_secs {
                player.state.duration_secs = dur.max(0.0);
                player.state.duration_known = dur > 0.0;
            }
            player.state.playing = playing;
            player.state.buffering = buffering;
            player.state.error = error;
            player.last_update = std::time::Instant::now();
        }
    }
}

/// Platform-neutral Android keycodes translated by [`AndroidHost::handle_android_key_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidKeyCode {
    Back,
    Enter,
    NumpadEnter,
    Tab,
    Del,
    ForwardDel,
    Escape,
    DpadLeft,
    DpadRight,
    DpadUp,
    DpadDown,
    Home,
    MoveEnd,
    PageUp,
    PageDown,
    Space,
    Cut,
    Copy,
    Paste,
    Character(char),
    Other,
}

/// Hardware / virtual punctuation & numpad keys mapped across US QWERTY shift layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidPunctuationKey {
    Comma,
    Period,
    Minus,
    Equals,
    LeftBracket,
    RightBracket,
    Backslash,
    Semicolon,
    Apostrophe,
    Slash,
    Grave,
    At,
    Plus,
    Star,
    Pound,
    NumpadDivide,
    NumpadMultiply,
    NumpadSubtract,
    NumpadAdd,
    NumpadDot,
    NumpadComma,
    NumpadEquals,
    NumpadLeftParen,
    NumpadRightParen,
}

/// Translate a punctuation/numpad key with active `shift` modifier into a printable character.
pub fn map_android_punctuation(key: AndroidPunctuationKey, shift: bool) -> char {
    match key {
        AndroidPunctuationKey::Comma => {
            if shift {
                '<'
            } else {
                ','
            }
        }
        AndroidPunctuationKey::Period => {
            if shift {
                '>'
            } else {
                '.'
            }
        }
        AndroidPunctuationKey::Minus => {
            if shift {
                '_'
            } else {
                '-'
            }
        }
        AndroidPunctuationKey::Equals => {
            if shift {
                '+'
            } else {
                '='
            }
        }
        AndroidPunctuationKey::LeftBracket => {
            if shift {
                '{'
            } else {
                '['
            }
        }
        AndroidPunctuationKey::RightBracket => {
            if shift {
                '}'
            } else {
                ']'
            }
        }
        AndroidPunctuationKey::Backslash => {
            if shift {
                '|'
            } else {
                '\\'
            }
        }
        AndroidPunctuationKey::Semicolon => {
            if shift {
                ':'
            } else {
                ';'
            }
        }
        AndroidPunctuationKey::Apostrophe => {
            if shift {
                '"'
            } else {
                '\''
            }
        }
        AndroidPunctuationKey::Slash => {
            if shift {
                '?'
            } else {
                '/'
            }
        }
        AndroidPunctuationKey::Grave => {
            if shift {
                '~'
            } else {
                '`'
            }
        }
        AndroidPunctuationKey::At => '@',
        AndroidPunctuationKey::Plus => '+',
        AndroidPunctuationKey::Star => '*',
        AndroidPunctuationKey::Pound => '#',
        AndroidPunctuationKey::NumpadDivide => '/',
        AndroidPunctuationKey::NumpadMultiply => '*',
        AndroidPunctuationKey::NumpadSubtract => '-',
        AndroidPunctuationKey::NumpadAdd => '+',
        AndroidPunctuationKey::NumpadDot => '.',
        AndroidPunctuationKey::NumpadComma => ',',
        AndroidPunctuationKey::NumpadEquals => '=',
        AndroidPunctuationKey::NumpadLeftParen => '(',
        AndroidPunctuationKey::NumpadRightParen => ')',
    }
}

/// Translate top-row digits `'0'..='9'` with Shift modifier cleanly.
pub fn map_android_digit(digit: char, shift: bool) -> char {
    if !shift {
        return digit;
    }
    match digit {
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        other => other,
    }
}

/// Commands emitted toward Android `InputMethodManager` via `GameActivity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AndroidImeCommand {
    ShowSoftInput,
    HideSoftInput,
    SyncTextState {
        text: String,
        selection_start: usize,
        selection_end: usize,
        compose_region: Option<(usize, usize)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyncedImeSnapshot {
    pub(crate) text: String,
    pub(crate) selection_start: usize,
    pub(crate) selection_end: usize,
    pub(crate) compose_region: Option<(usize, usize)>,
}

pub(crate) fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
