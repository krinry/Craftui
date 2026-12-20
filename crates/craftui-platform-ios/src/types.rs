use crate::host::IosAppHost;
use craftui_core::{Insets, MediaPlaybackBackend, MediaPlaybackState, PlatformViewId};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
struct IosPlayer {
    _uri: String,
    state: MediaPlaybackState,
    last_update: std::time::Instant,
}

/// iOS AVPlayer / MediaPlayer backend bridging Metal / CVPixelBuffer and UIKit overlay playback.
#[derive(Debug, Default, Clone)]
pub struct IosAvPlayerBackend {
    players: Arc<Mutex<HashMap<PlatformViewId, IosPlayer>>>,
    next_id: Arc<AtomicUsize>,
    bridge: Option<Arc<crate::services::IosBridgeState>>,
}

impl IosAvPlayerBackend {
    pub fn new() -> Self {
        Self {
            players: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(AtomicUsize::new(1)),
            bridge: None,
        }
    }

    /// Attach a live [`IosBridgeState`] so playback commands dispatch to `AVFoundation.AVPlayer`.
    pub fn with_bridge(bridge: Arc<crate::services::IosBridgeState>) -> Self {
        Self {
            players: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(AtomicUsize::new(1)),
            bridge: Some(bridge),
        }
    }
}

impl MediaPlaybackBackend for IosAvPlayerBackend {
    fn open_player(&self, uri: &str, autoplay: bool) -> Option<PlatformViewId> {
        if uri.trim().is_empty() {
            return None;
        }
        let raw = self.next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let id = PlatformViewId::from_raw(raw);
        if let Ok(mut map) = self.players.lock() {
            map.insert(
                id,
                IosPlayer {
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

impl IosAvPlayerBackend {
    /// Apply real playback telemetry reported by `AVPlayer` periodic time observers.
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

/// iOS native view hosting strategy inside CraftUI `PlatformView`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IosPlatformViewMode {
    /// Zero-copy `CVPixelBufferRef` -> `MTLTexture` / `TextureHandle` composited directly inside Vello.
    ExternalCvPixelBuffer { cv_pixel_buffer_ptr: usize },
    /// Transparent UIKit `UIView` overlay cutout coordinated via `PaintCommand::PlatformViewHole`.
    HolePunchUiView { view_id: PlatformViewId },
}

/// Pixel format reported by a CoreVideo [`CvPixelBufferBridge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CvPixelBufferFormat {
    Rgba8,
    /// `kCVPixelFormatType_32BGRA` (native iOS `AVCaptureVideoDataOutput` / `CAMetalLayer` format).
    Bgra8,
}

/// CPU/IOSurface frame payload acquired from a CoreVideo `CVPixelBufferRef`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CvPixelBufferFrame {
    pub width: u32,
    pub height: u32,
    pub bytes_per_row: usize,
    pub format: CvPixelBufferFormat,
    pub bytes: Vec<u8>,
}

/// Trait bridging native `CVPixelBufferRef` (Swift/ObjC camera, video, or ARKit feeds) into CraftUI.
pub trait CvPixelBufferBridge: Send + Sync {
    fn acquire_latest_frame(&mut self) -> Option<CvPixelBufferFrame>;
}

/// Convert packed or strided `BGRA8` pixels from `kCVPixelFormatType_32BGRA` into packed straight `RGBA8`.
pub fn bgra_frame_to_packed_rgba(frame: &CvPixelBufferFrame) -> Vec<u8> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let row_bytes = w.saturating_mul(4);
    let mut out = vec![0u8; row_bytes.saturating_mul(h)];
    let stride = frame.bytes_per_row.max(row_bytes);

    for y in 0..h {
        let src_start = y * stride;
        let dst_start = y * row_bytes;
        if src_start + row_bytes > frame.bytes.len() {
            break;
        }
        let src_row = &frame.bytes[src_start..src_start + row_bytes];
        let dst_row = &mut out[dst_start..dst_start + row_bytes];
        match frame.format {
            CvPixelBufferFormat::Rgba8 => dst_row.copy_from_slice(src_row),
            CvPixelBufferFormat::Bgra8 => {
                for (dst_px, src_px) in dst_row
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(src_row.as_chunks::<4>().0)
                {
                    dst_px[0] = src_px[2];
                    dst_px[1] = src_px[1];
                    dst_px[2] = src_px[0];
                    dst_px[3] = src_px[3];
                }
            }
        }
    }
    out
}

/// iOS window & notch / Dynamic Island safe area insets in logical points (`pt`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IosSafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl From<IosSafeAreaInsets> for Insets {
    fn from(v: IosSafeAreaInsets) -> Self {
        Insets::new(v.top, v.right, v.bottom, v.left)
    }
}

/// `UIResponder.keyboardWillChangeFrameNotification` transition state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IosKeyboardFrame {
    pub overlap_height_pt: f32,
    pub visible: bool,
}

/// Desired UIKit keyboard state emitted after each iOS frame step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IosImeCommand {
    BecomeFirstResponder,
    ResignFirstResponder,
    SyncText(String),
}

/// C-ABI callback invoked by UIKit launcher to populate the root CraftUI [`WidgetTree`].
pub type IosBuildUiCallback = extern "C" fn(host: *mut IosAppHost, user_data: *mut c_void);
