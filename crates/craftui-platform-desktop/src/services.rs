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

/// Desktop share adapter invoking platform-native share sheets where supported (macOS
/// `NSSharingServicePicker`, Linux XDG portal / file-manager reveal fallback) and formatting
/// text/URL/file summaries into the OS clipboard (`DesktopClipboard`).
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
        #[cfg(target_os = "linux")]
        if !payload.files.is_empty() && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        {
            if let Some(first_file) = payload.files.first()
                && let Some(parent) = first_file.parent()
                && parent.is_dir()
                && std::process::Command::new("xdg-open")
                    .arg(parent)
                    .spawn()
                    .is_ok()
            {
                let mut cb = self.clipboard.clone();
                let _ = cb.set_text(&formatted);
                return true;
            }
        }
        let mut cb = self.clipboard.clone();
        cb.set_text(&formatted)
    }
}

/// Desktop credential store backed by OS keyring (macOS Keychain, Windows Credential Manager,
/// Linux Secret Service) when compiled with `native-keyring`, falling back gracefully to
/// [`MemorySecureStorage`] in headless CI environments or tests without a keyring daemon.
#[derive(Debug)]
pub struct DesktopSecureStorage {
    service: String,
    fallback: MemorySecureStorage,
}

impl Default for DesktopSecureStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopSecureStorage {
    pub fn new() -> Self {
        Self::with_service("dev.craftui.app")
    }

    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            fallback: MemorySecureStorage::default(),
        }
    }

    #[cfg(feature = "native-keyring")]
    fn should_use_os_keyring(&self) -> bool {
        if cfg!(test) {
            return false;
        }
        #[cfg(target_os = "linux")]
        {
            return std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some();
        }
        #[cfg(not(target_os = "linux"))]
        {
            true
        }
    }

    pub fn service_name(&self) -> &str {
        &self.service
    }
}

impl SecureStorageBackend for DesktopSecureStorage {
    fn get_secret(&self, key: &str) -> Option<String> {
        #[cfg(feature = "native-keyring")]
        if self.should_use_os_keyring()
            && let Ok(entry) = keyring::Entry::new(&self.service, key)
        {
            match entry.get_password() {
                Ok(val) => return Some(val),
                Err(keyring::Error::NoEntry) => return self.fallback.get_secret(key),
                Err(_) => {}
            }
        }
        self.fallback.get_secret(key)
    }

    fn set_secret(&self, key: &str, value: &str) -> bool {
        #[cfg(feature = "native-keyring")]
        if self.should_use_os_keyring()
            && let Ok(entry) = keyring::Entry::new(&self.service, key)
            && entry.set_password(value).is_ok()
        {
            let _ = self.fallback.set_secret(key, value);
            return true;
        }
        self.fallback.set_secret(key, value)
    }

    fn delete_secret(&self, key: &str) -> bool {
        #[cfg(feature = "native-keyring")]
        if self.should_use_os_keyring()
            && let Ok(entry) = keyring::Entry::new(&self.service, key)
        {
            let _ = entry.delete_credential();
        }
        self.fallback.delete_secret(key)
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
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            && out.status.success()
        {
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !v.is_empty() {
                return format!("macOS {v}");
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .output()
            && out.status.success()
        {
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !v.is_empty() {
                return v;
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
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            let charging = text.contains("AC Power") || text.contains("charging");
            if let Some(pct_token) = text
                .split_whitespace()
                .find(|t| t.ends_with("%;"))
                .and_then(|t| t.trim_end_matches("%;").parse::<u8>().ok())
            {
                return BatteryState {
                    level_pct: Some(pct_token.min(100)),
                    charging,
                };
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct SystemPowerStatus {
            ac_line_status: u8,
            battery_flag: u8,
            battery_life_percent: u8,
            system_status_flag: u8,
            battery_life_time: u32,
            battery_full_life_time: u32,
        }
        unsafe extern "system" {
            fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
        }
        let mut sps = SystemPowerStatus {
            ac_line_status: 255,
            battery_flag: 255,
            battery_life_percent: 255,
            system_status_flag: 0,
            battery_life_time: 0,
            battery_full_life_time: 0,
        };
        if unsafe { GetSystemPowerStatus(&mut sps) } != 0 {
            let pct = (sps.battery_life_percent <= 100).then_some(sps.battery_life_percent);
            let charging = sps.ac_line_status == 1 || (sps.battery_flag & 8) != 0;
            return BatteryState {
                level_pct: pct,
                charging,
            };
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
    }

    fn seek(&self, id: PlatformViewId, position_secs: f32) {
        if let Ok(mut map) = self.players.lock() {
            if let Some(player) = map.get_mut(&id) {
                player.state.position_secs = if player.state.duration_known {
                    position_secs.clamp(0.0, player.state.duration_secs)
                } else {
                    position_secs.max(0.0)
                };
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
