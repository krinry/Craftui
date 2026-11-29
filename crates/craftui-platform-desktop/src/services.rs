use craftui_core::{
    BatteryState, ClipboardBackend, DeviceCapabilitiesBackend, DeviceInfo, GlobalShortcut,
    KeyEvent, MediaPlaybackBackend, MediaPlaybackState, MemorySecureStorage, NetworkStatus,
    PlatformServices, PlatformViewId, SecureStorageBackend, ShareBackend, SharePayload,
    SystemTrayBackend, TrayMenuItem,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::clipboard::DesktopClipboard;
use crate::file_dialog::DesktopFileDialog;
use crate::permissions::DesktopPermissionBackend;

/// Desktop share adapter formatting shared text/URL/file summaries into the OS clipboard (`DesktopClipboard`).
#[derive(Clone, Default)]
pub struct DesktopShareBackend {
    clipboard: DesktopClipboard,
}

impl DesktopShareBackend {
    pub fn new(clipboard: DesktopClipboard) -> Self {
        Self { clipboard }
    }

    pub fn format_payload(payload: &SharePayload) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(title) = payload.title.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(title.trim().to_string());
        }
        if let Some(text) = payload.text.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(text.trim().to_string());
        }
        if let Some(url) = payload.url.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(url.trim().to_string());
        }
        if !payload.files.is_empty() {
            let paths: Vec<String> = payload
                .files
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            parts.push(paths.join(", "));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n"))
        }
    }
}

impl ShareBackend for DesktopShareBackend {
    fn share(&self, payload: &SharePayload) -> bool {
        let Some(formatted) = Self::format_payload(payload) else {
            return false;
        };
        let mut cb = self.clipboard.clone();
        cb.set_text(&formatted)
    }
}

/// Desktop session credential store backed by [`MemorySecureStorage`].
#[derive(Debug, Default)]
pub struct DesktopSecureStorage {
    inner: MemorySecureStorage,
}

impl DesktopSecureStorage {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecureStorageBackend for DesktopSecureStorage {
    fn get_secret(&self, key: &str) -> Option<String> {
        self.inner.get_secret(key)
    }

    fn set_secret(&self, key: &str, value: &str) -> bool {
        self.inner.set_secret(key, value)
    }

    fn delete_secret(&self, key: &str) -> bool {
        self.inner.delete_secret(key)
    }
}

/// Desktop hardware/OS telemetry provider reading `/etc/os-release`, sysfs network interfaces, and
/// battery sysfs on Linux with deterministic fallbacks on macOS/Windows/CI hosts.
#[derive(Debug, Default)]
pub struct DesktopDeviceCapabilities {
    network_override: Mutex<Option<NetworkStatus>>,
    battery_override: Mutex<Option<BatteryState>>,
}

impl DesktopDeviceCapabilities {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_network_override(&self, status: Option<NetworkStatus>) {
        if let Ok(mut guard) = self.network_override.lock() {
            *guard = status;
        }
    }

    pub fn set_battery_override(&self, state: Option<BatteryState>) {
        if let Ok(mut guard) = self.battery_override.lock() {
            *guard = state;
        }
    }
}

fn read_desktop_os_version() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = std::fs::read_to_string("/etc/os-release") {
            for line in content.lines() {
                if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
                    return rest.trim().trim_matches('"').to_string();
                }
            }
        }
    }
    std::env::consts::FAMILY.to_string()
}

fn probe_desktop_network() -> NetworkStatus {
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/net") {
            let mut saw_any = false;
            let mut has_wifi = false;
            let mut has_ethernet = false;
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str == "lo" {
                    continue;
                }
                saw_any = true;
                let path = entry.path();
                if let Ok(state) = std::fs::read_to_string(path.join("operstate"))
                    && state.trim() == "up"
                {
                    if path.join("wireless").exists() || name_str.starts_with("wl") {
                        has_wifi = true;
                    } else {
                        has_ethernet = true;
                    }
                }
            }
            if has_wifi {
                return NetworkStatus::Wifi;
            }
            if has_ethernet {
                return NetworkStatus::Ethernet;
            }
            if saw_any {
                return NetworkStatus::Offline;
            }
        }
    }
    NetworkStatus::Unknown
}

fn probe_desktop_battery() -> BatteryState {
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if !name.to_string_lossy().starts_with("BAT") {
                    continue;
                }
                let path = entry.path();
                let pct = std::fs::read_to_string(path.join("capacity"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .map(|v| v.min(100));
                let charging = std::fs::read_to_string(path.join("status"))
                    .map(|s| matches!(s.trim(), "Charging" | "Full"))
                    .unwrap_or(false);
                if pct.is_some() {
                    return BatteryState {
                        level_pct: pct,
                        charging,
                    };
                }
            }
        }
    }
    BatteryState::default()
}

impl DeviceCapabilitiesBackend for DesktopDeviceCapabilities {
    fn device_info(&self) -> DeviceInfo {
        DeviceInfo {
            os: std::env::consts::OS.to_string(),
            model: std::env::consts::ARCH.to_string(),
            os_version: read_desktop_os_version(),
            sdk_int: None,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn network_status(&self) -> NetworkStatus {
        if let Ok(guard) = self.network_override.lock()
            && let Some(status) = *guard
        {
            return status;
        }
        probe_desktop_network()
    }

    fn battery_state(&self) -> BatteryState {
        if let Ok(guard) = self.battery_override.lock()
            && let Some(state) = *guard
        {
            return state;
        }
        probe_desktop_battery()
    }
}

#[derive(Debug, Clone)]
struct DesktopPlayer {
    _uri: String,
    state: MediaPlaybackState,
    last_update: std::time::Instant,
}

/// Desktop media player backend tracking active video/audio playback states and texture bridges.
#[derive(Debug, Default, Clone)]
pub struct DesktopMediaPlaybackBackend {
    players: Arc<Mutex<HashMap<PlatformViewId, DesktopPlayer>>>,
    next_id: Arc<AtomicUsize>,
}

impl DesktopMediaPlaybackBackend {
    pub fn new() -> Self {
        Self {
            players: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(AtomicUsize::new(1)),
        }
    }
}

impl MediaPlaybackBackend for DesktopMediaPlaybackBackend {
    fn open_player(&self, uri: &str, autoplay: bool) -> Option<PlatformViewId> {
        if uri.trim().is_empty() {
            return None;
        }
        let raw = self.next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let id = PlatformViewId::from_raw(raw);
        if let Ok(mut map) = self.players.lock() {
            map.insert(
                id,
                DesktopPlayer {
                    _uri: uri.to_string(),
                    state: MediaPlaybackState {
                        playing: autoplay,
                        position_secs: 0.0,
                        duration_secs: 180.0,
                        volume: 1.0,
                        muted: false,
                    },
                    last_update: std::time::Instant::now(),
                },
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
                        player.state.position_secs =
                            (player.state.position_secs + elapsed).min(player.state.duration_secs);
                    }
                    player.state.playing = playing;
                    player.last_update = std::time::Instant::now();
                }
            }
        }
    }

    fn seek(&self, id: PlatformViewId, position_secs: f32) {
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                player.state.position_secs = position_secs.clamp(0.0, player.state.duration_secs);
                player.last_update = std::time::Instant::now();
            }
        }
    }

    fn set_volume(&self, id: PlatformViewId, volume: f32) {
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                player.state.volume = volume.clamp(0.0, 1.0);
            }
        }
    }

    fn set_muted(&self, id: PlatformViewId, muted: bool) {
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                player.state.muted = muted;
            }
        }
    }

    fn get_state(&self, id: PlatformViewId) -> Option<MediaPlaybackState> {
        let mut map = self.players.lock().ok()?;
        let player = map.get_mut(&id)?;
        if player.state.playing {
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
    }
}

/// Desktop system tray & global shortcuts backend.
#[derive(Clone, Default)]
pub struct DesktopSystemTrayBackend {
    inner: Arc<Mutex<DesktopTrayState>>,
}

#[derive(Default)]
struct DesktopTrayState {
    tooltip: String,
    visible: bool,
    menu: Vec<TrayMenuItem>,
    menu_callbacks: HashMap<String, Arc<dyn Fn() + Send + Sync>>,
    shortcuts: Vec<(GlobalShortcut, Arc<dyn Fn() + Send + Sync>)>,
}

impl DesktopSystemTrayBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SystemTrayBackend for DesktopSystemTrayBackend {
    fn set_tooltip(&self, tooltip: &str) {
        if let Ok(mut st) = self.inner.lock() {
            st.tooltip = tooltip.to_string();
        }
    }

    fn tooltip(&self) -> String {
        self.inner
            .lock()
            .map(|st| st.tooltip.clone())
            .unwrap_or_default()
    }

    fn set_visible(&self, visible: bool) {
        if let Ok(mut st) = self.inner.lock() {
            st.visible = visible;
        }
    }

    fn is_visible(&self) -> bool {
        self.inner.lock().map(|st| st.visible).unwrap_or(false)
    }

    fn set_menu(&self, items: Vec<TrayMenuItem>) {
        if let Ok(mut st) = self.inner.lock() {
            st.menu = items;
        }
    }

    fn menu(&self) -> Vec<TrayMenuItem> {
        self.inner
            .lock()
            .map(|st| st.menu.clone())
            .unwrap_or_default()
    }

    fn trigger_menu_item(&self, item_id: &str) -> bool {
        let cb = self.inner.lock().ok().and_then(|st| {
            let item = st.menu.iter().find(|m| m.id == item_id)?;
            if !item.enabled || item.is_separator {
                return None;
            }
            st.menu_callbacks.get(item_id).cloned()
        });
        if let Some(f) = cb {
            f();
            true
        } else {
            false
        }
    }

    fn register_shortcut(&self, shortcut: GlobalShortcut, cb: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut st) = self.inner.lock() {
            st.shortcuts.retain(|(s, _)| s.id != shortcut.id);
            st.shortcuts.push((shortcut, cb));
        }
    }

    fn unregister_shortcut(&self, id: &str) -> bool {
        if let Ok(mut st) = self.inner.lock() {
            let before = st.shortcuts.len();
            st.shortcuts.retain(|(s, _)| s.id != id);
            st.shortcuts.len() != before
        } else {
            false
        }
    }

    fn shortcuts(&self) -> Vec<GlobalShortcut> {
        self.inner
            .lock()
            .map(|st| st.shortcuts.iter().map(|(s, _)| s.clone()).collect())
            .unwrap_or_default()
    }

    fn dispatch_key_event(&self, ev: &KeyEvent) -> bool {
        let cb = self.inner.lock().ok().and_then(|st| {
            st.shortcuts
                .iter()
                .find(|(s, _)| s.matches_chord(ev))
                .map(|(_, cb)| cb.clone())
        });
        let Some(cb) = cb else {
            return false;
        };
        if !ev.repeat {
            cb();
        }
        true
    }
}

pub fn default_desktop_services() -> PlatformServices {
    let clipboard = DesktopClipboard::default();
    PlatformServices::new(clipboard.clone(), DesktopFileDialog)
        .with_permissions(DesktopPermissionBackend::new())
        .with_share(DesktopShareBackend::new(clipboard))
        .with_secure_storage(DesktopSecureStorage::new())
        .with_device_capabilities(DesktopDeviceCapabilities::new())
        .with_media_playback(DesktopMediaPlaybackBackend::new())
        .with_system_tray(DesktopSystemTrayBackend::new())
}
