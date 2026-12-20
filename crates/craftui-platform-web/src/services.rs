use crate::dom::WebClipboard;
#[cfg(target_arch = "wasm32")]
use crate::runner::wasm_runner;
use craftui_core::{
    AppLifecycleEvent, BatteryState, ClipboardBackend, DeviceCapabilitiesBackend, DeviceInfo,
    FileDialogBackend, FileDialogRequest, HapticStyle, HapticsBackend, NetworkStatus, Permission,
    PermissionBackend, PermissionStatus, SecureStorageBackend, ShareBackend, SharePayload,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub fn web_permission_descriptor(permission: &Permission) -> Option<&'static str> {
    match permission {
        Permission::Camera => Some("camera"),
        Permission::Microphone => Some("microphone"),
        Permission::LocationWhenInUse | Permission::LocationCoarse | Permission::LocationAlways => {
            Some("geolocation")
        }
        Permission::Notifications => Some("notifications"),
        Permission::ClipboardRead => Some("clipboard-read"),
        Permission::Bluetooth | Permission::BluetoothScan | Permission::BluetoothConnect => {
            Some("bluetooth")
        }
        Permission::Nfc => Some("nfc"),
        Permission::Sensors | Permission::MotionActivity => Some("accelerometer"),
        Permission::MediaProjection => Some("display-capture"),
        Permission::BackgroundRefresh => Some("periodic-background-sync"),
        _ => None,
    }
}

/// Parse a DOM Permissions API / Notification API status string (`"granted"`, `"denied"`, `"prompt"`, `"default"`).
pub fn parse_web_permission_state(state: &str) -> PermissionStatus {
    match state.trim().to_ascii_lowercase().as_str() {
        "granted" => PermissionStatus::Granted,
        "denied" => PermissionStatus::Denied,
        "prompt" | "default" => PermissionStatus::NotDetermined,
        _ => PermissionStatus::Unsupported,
    }
}

/// Shared Web platform bridge holding browser permission cache, session secrets, device info,
/// network/battery telemetry, and tab visibility lifecycle history.
#[derive(Debug)]
pub struct WebBridgeState {
    statuses: Mutex<HashMap<Permission, PermissionStatus>>,
    secure_entries: Mutex<HashMap<String, String>>,
    device_info: Mutex<DeviceInfo>,
    network_status: Mutex<NetworkStatus>,
    battery_state: Mutex<BatteryState>,
    lifecycle_history: Mutex<Vec<AppLifecycleEvent>>,
}

impl Default for WebBridgeState {
    fn default() -> Self {
        Self::new()
    }
}

impl WebBridgeState {
    pub fn new() -> Self {
        Self {
            statuses: Mutex::new(HashMap::new()),
            secure_entries: Mutex::new(HashMap::new()),
            device_info: Mutex::new(DeviceInfo {
                os: "Web".to_string(),
                model: "Browser".to_string(),
                os_version: String::new(),
                sdk_int: None,
                app_version: env!("CARGO_PKG_VERSION").to_string(),
            }),
            network_status: Mutex::new(NetworkStatus::Unknown),
            battery_state: Mutex::new(BatteryState::default()),
            lifecycle_history: Mutex::new(Vec::new()),
        }
    }

    pub fn set_permission_status(&self, permission: Permission, status: PermissionStatus) {
        if let Ok(mut guard) = self.statuses.lock() {
            guard.insert(permission, status);
        }
    }

    pub fn permission_status(&self, permission: &Permission) -> Option<PermissionStatus> {
        self.statuses
            .lock()
            .ok()
            .and_then(|g| g.get(permission).copied())
    }

    pub fn set_device_info(&self, info: DeviceInfo) {
        if let Ok(mut guard) = self.device_info.lock() {
            *guard = info;
        }
    }

    pub fn device_info(&self) -> DeviceInfo {
        self.device_info
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn set_network_status(&self, status: NetworkStatus) {
        if let Ok(mut guard) = self.network_status.lock() {
            *guard = status;
        }
    }

    pub fn network_status(&self) -> NetworkStatus {
        self.network_status.lock().map(|g| *g).unwrap_or_default()
    }

    pub fn set_battery_state(&self, state: BatteryState) {
        if let Ok(mut guard) = self.battery_state.lock() {
            *guard = state;
        }
    }

    pub fn battery_state(&self) -> BatteryState {
        self.battery_state.lock().map(|g| *g).unwrap_or_default()
    }

    pub fn push_lifecycle_event(&self, event: AppLifecycleEvent) {
        if let Ok(mut guard) = self.lifecycle_history.lock() {
            guard.push(event);
        }
    }

    pub fn lifecycle_history(&self) -> Vec<AppLifecycleEvent> {
        self.lifecycle_history
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn hydrate_from_browser(self: &Arc<Self>, on_update: impl Fn() + Clone + 'static) {
        use wasm_bindgen::JsCast;
        let Some(window) = web_sys::window() else {
            return;
        };
        let nav = window.navigator();

        self.refresh_online_from_navigator(&nav);

        let platform = js_sys::Reflect::get(&nav, &wasm_bindgen::JsValue::from_str("platform"))
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_else(|| "Browser".to_string());
        let ua = js_sys::Reflect::get(&nav, &wasm_bindgen::JsValue::from_str("userAgent"))
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default();
        self.set_device_info(DeviceInfo {
            os: "Web".to_string(),
            model: platform,
            os_version: ua,
            sdk_int: None,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        });

        if let Some(notif_status) = read_browser_notification_permission(&window) {
            self.set_permission_status(Permission::Notifications, notif_status);
        }

        for perm in [
            Permission::Camera,
            Permission::Microphone,
            Permission::LocationWhenInUse,
            Permission::Notifications,
            Permission::ClipboardRead,
            Permission::MediaProjection,
        ] {
            query_browser_permission_async(self.clone(), perm, on_update.clone());
        }

        if let Ok(get_bat) =
            js_sys::Reflect::get(&nav, &wasm_bindgen::JsValue::from_str("getBattery"))
            && let Some(func) = get_bat.dyn_ref::<js_sys::Function>()
            && let Ok(prom_val) = func.call0(&nav)
            && let Ok(promise) = prom_val.dyn_into::<js_sys::Promise>()
        {
            let bridge = self.clone();
            let wake = on_update;
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(mgr) = wasm_bindgen_futures::JsFuture::from(promise).await {
                    let level =
                        js_sys::Reflect::get(&mgr, &wasm_bindgen::JsValue::from_str("level"))
                            .ok()
                            .and_then(|v| v.as_f64())
                            .map(|f| (f * 100.0).round().clamp(0.0, 100.0) as u8);
                    let charging =
                        js_sys::Reflect::get(&mgr, &wasm_bindgen::JsValue::from_str("charging"))
                            .ok()
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                    bridge.set_battery_state(BatteryState {
                        level_pct: level,
                        charging,
                    });
                    wake();
                }
            });
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn refresh_online_from_navigator(&self, nav: &web_sys::Navigator) {
        let online = js_sys::Reflect::get(nav, &wasm_bindgen::JsValue::from_str("onLine"))
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !online {
            self.set_network_status(NetworkStatus::Offline);
            return;
        }
        let conn_type = js_sys::Reflect::get(nav, &wasm_bindgen::JsValue::from_str("connection"))
            .ok()
            .and_then(|c| {
                js_sys::Reflect::get(&c, &wasm_bindgen::JsValue::from_str("type"))
                    .ok()
                    .and_then(|t| t.as_string())
            })
            .unwrap_or_default();
        let status = match conn_type.to_ascii_lowercase().as_str() {
            "cellular" => NetworkStatus::Cellular,
            "ethernet" => NetworkStatus::Ethernet,
            "wifi" => NetworkStatus::Wifi,
            "none" => NetworkStatus::Offline,
            _ => NetworkStatus::Wifi,
        };
        self.set_network_status(status);
    }
}

#[cfg(target_arch = "wasm32")]
fn read_browser_notification_permission(window: &web_sys::Window) -> Option<PermissionStatus> {
    let notif =
        js_sys::Reflect::get(window, &wasm_bindgen::JsValue::from_str("Notification")).ok()?;
    let perm = js_sys::Reflect::get(&notif, &wasm_bindgen::JsValue::from_str("permission"))
        .ok()?
        .as_string()?;
    Some(parse_web_permission_state(&perm))
}

#[cfg(target_arch = "wasm32")]
fn query_browser_permission_async(
    bridge: Arc<WebBridgeState>,
    permission: Permission,
    on_update: impl Fn() + 'static,
) {
    use wasm_bindgen::JsCast;
    let Some(descriptor) = web_permission_descriptor(&permission) else {
        return;
    };
    let Some(window) = web_sys::window() else {
        return;
    };
    let nav = window.navigator();
    let Ok(perms_obj) = js_sys::Reflect::get(&nav, &wasm_bindgen::JsValue::from_str("permissions"))
    else {
        return;
    };
    let Ok(query_fn_val) =
        js_sys::Reflect::get(&perms_obj, &wasm_bindgen::JsValue::from_str("query"))
    else {
        return;
    };
    let Ok(query_fn) = query_fn_val.dyn_into::<js_sys::Function>() else {
        return;
    };
    let desc = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &desc,
        &wasm_bindgen::JsValue::from_str("name"),
        &wasm_bindgen::JsValue::from_str(descriptor),
    );
    let Ok(prom_val) = query_fn.call1(&perms_obj, &desc) else {
        return;
    };
    let Ok(promise) = prom_val.dyn_into::<js_sys::Promise>() else {
        return;
    };
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(status_obj) = wasm_bindgen_futures::JsFuture::from(promise).await
            && let Ok(state_val) =
                js_sys::Reflect::get(&status_obj, &wasm_bindgen::JsValue::from_str("state"))
            && let Some(state_str) = state_val.as_string()
        {
            bridge.set_permission_status(permission, parse_web_permission_state(&state_str));
            on_update();
        }
    });
}

/// Web browser permission bridge querying `navigator.permissions` & `Notification.permission`
/// without ever blocking the browser main thread.
#[derive(Clone, Debug)]
pub struct WebPermissionBackend {
    bridge: Arc<WebBridgeState>,
}

impl WebPermissionBackend {
    pub fn new(bridge: Arc<WebBridgeState>) -> Self {
        Self { bridge }
    }
}

impl PermissionBackend for WebPermissionBackend {
    fn check(&self, permission: &Permission) -> PermissionStatus {
        if let Some(cached) = self.bridge.permission_status(permission) {
            return cached;
        }
        #[cfg(target_arch = "wasm32")]
        if *permission == Permission::Notifications
            && let Some(win) = web_sys::window()
            && let Some(st) = read_browser_notification_permission(&win)
        {
            self.bridge.set_permission_status(permission.clone(), st);
            return st;
        }
        if web_permission_descriptor(permission).is_some() {
            PermissionStatus::NotDetermined
        } else {
            PermissionStatus::Unsupported
        }
    }

    fn request(&self, permission: &Permission) -> PermissionStatus {
        let current = self.check(permission);
        if current != PermissionStatus::NotDetermined {
            return current;
        }
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if *permission == Permission::Notifications
                && let Some(window) = web_sys::window()
                && let Ok(notif) =
                    js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str("Notification"))
                && let Ok(req_fn_val) = js_sys::Reflect::get(
                    &notif,
                    &wasm_bindgen::JsValue::from_str("requestPermission"),
                )
                && let Ok(req_fn) = req_fn_val.dyn_into::<js_sys::Function>()
                && let Ok(prom_val) = req_fn.call0(&notif)
                && let Ok(promise) = prom_val.dyn_into::<js_sys::Promise>()
            {
                let bridge = self.bridge.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Ok(res) = wasm_bindgen_futures::JsFuture::from(promise).await
                        && let Some(s) = res.as_string()
                    {
                        bridge.set_permission_status(
                            Permission::Notifications,
                            parse_web_permission_state(&s),
                        );
                        wasm_runner::request_all_frames();
                    }
                });
            } else {
                query_browser_permission_async(
                    self.bridge.clone(),
                    permission.clone(),
                    wasm_runner::request_all_frames,
                );
            }
        }
        current
    }

    fn should_show_rationale(&self, _permission: &Permission) -> bool {
        false
    }

    fn open_app_settings(&self) -> bool {
        false
    }
}

/// Web vibration haptics bridge calling `navigator.vibrate(ms)` when supported by mobile browsers.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebHapticsBackend;

impl WebHapticsBackend {
    pub const fn duration_ms(style: HapticStyle) -> f64 {
        match style {
            HapticStyle::Selection => 8.0,
            HapticStyle::Light => 12.0,
            HapticStyle::Success => 18.0,
            HapticStyle::Medium => 25.0,
            HapticStyle::Warning => 35.0,
            HapticStyle::Heavy => 45.0,
            HapticStyle::Error => 60.0,
        }
    }
}

impl HapticsBackend for WebHapticsBackend {
    fn trigger(&self, #[allow(unused_variables)] style: HapticStyle) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(window) = web_sys::window() {
                let nav = window.navigator();
                if let Ok(vibrate_val) =
                    js_sys::Reflect::get(&nav, &wasm_bindgen::JsValue::from_str("vibrate"))
                    && let Ok(vibrate_fn) = vibrate_val.dyn_into::<js_sys::Function>()
                    && let Ok(res) = vibrate_fn.call1(
                        &nav,
                        &wasm_bindgen::JsValue::from_f64(Self::duration_ms(style)),
                    )
                {
                    return res.as_bool().unwrap_or(false);
                }
            }
        }
        false
    }
}

/// Web Share API (`navigator.share`) bridge with clipboard copy fallback for browsers without Web Share.
#[derive(Clone, Default)]
pub struct WebShareBackend {
    clipboard: WebClipboard,
}

impl WebShareBackend {
    pub fn new(clipboard: WebClipboard) -> Self {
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

impl ShareBackend for WebShareBackend {
    fn share(&self, payload: &SharePayload) -> bool {
        let Some(formatted) = Self::format_payload(payload) else {
            return false;
        };
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(window) = web_sys::window() {
                let nav = window.navigator();
                if let Ok(share_val) =
                    js_sys::Reflect::get(&nav, &wasm_bindgen::JsValue::from_str("share"))
                    && let Ok(share_fn) = share_val.dyn_into::<js_sys::Function>()
                {
                    let data = js_sys::Object::new();
                    if let Some(ref title) = payload.title {
                        let _ = js_sys::Reflect::set(
                            &data,
                            &wasm_bindgen::JsValue::from_str("title"),
                            &wasm_bindgen::JsValue::from_str(title),
                        );
                    }
                    if let Some(ref text) = payload.text {
                        let _ = js_sys::Reflect::set(
                            &data,
                            &wasm_bindgen::JsValue::from_str("text"),
                            &wasm_bindgen::JsValue::from_str(text),
                        );
                    }
                    if let Some(ref url) = payload.url {
                        let _ = js_sys::Reflect::set(
                            &data,
                            &wasm_bindgen::JsValue::from_str("url"),
                            &wasm_bindgen::JsValue::from_str(url),
                        );
                    }
                    if let Ok(prom_val) = share_fn.call1(&nav, &data) {
                        if let Ok(promise) = prom_val.dyn_into::<js_sys::Promise>() {
                            wasm_bindgen_futures::spawn_local(async move {
                                let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
                            });
                        }
                        return true;
                    }
                }
            }
        }
        let mut cb = self.clipboard.clone();
        cb.set_text(&formatted)
    }
}

/// Web credential store backed by an in-memory cache mirrored to browser `window.sessionStorage`.
#[derive(Clone, Debug)]
pub struct WebSecureStorage {
    bridge: Arc<WebBridgeState>,
}

impl WebSecureStorage {
    pub fn new(bridge: Arc<WebBridgeState>) -> Self {
        Self { bridge }
    }

    #[cfg(target_arch = "wasm32")]
    fn storage_key(key: &str) -> String {
        format!("craftui_secret:{key}")
    }
}

impl SecureStorageBackend for WebSecureStorage {
    fn get_secret(&self, key: &str) -> Option<String> {
        if let Ok(guard) = self.bridge.secure_entries.lock()
            && let Some(val) = guard.get(key)
        {
            return Some(val.clone());
        }
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(window) = web_sys::window()
                && let Ok(storage) = js_sys::Reflect::get(
                    &window,
                    &wasm_bindgen::JsValue::from_str("sessionStorage"),
                )
                && !storage.is_null()
                && !storage.is_undefined()
                && let Ok(get_fn_val) =
                    js_sys::Reflect::get(&storage, &wasm_bindgen::JsValue::from_str("getItem"))
                && let Ok(get_fn) = get_fn_val.dyn_into::<js_sys::Function>()
                && let Ok(val) = get_fn.call1(
                    &storage,
                    &wasm_bindgen::JsValue::from_str(&Self::storage_key(key)),
                )
                && let Some(s) = val.as_string()
            {
                if let Ok(mut guard) = self.bridge.secure_entries.lock() {
                    guard.insert(key.to_string(), s.clone());
                }
                return Some(s);
            }
        }
        None
    }

    fn set_secret(&self, key: &str, value: &str) -> bool {
        let cached = if let Ok(mut guard) = self.bridge.secure_entries.lock() {
            guard.insert(key.to_string(), value.to_string());
            true
        } else {
            false
        };
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(window) = web_sys::window()
                && let Ok(storage) = js_sys::Reflect::get(
                    &window,
                    &wasm_bindgen::JsValue::from_str("sessionStorage"),
                )
                && !storage.is_null()
                && !storage.is_undefined()
                && let Ok(set_fn_val) =
                    js_sys::Reflect::get(&storage, &wasm_bindgen::JsValue::from_str("setItem"))
                && let Ok(set_fn) = set_fn_val.dyn_into::<js_sys::Function>()
            {
                let _ = set_fn.call2(
                    &storage,
                    &wasm_bindgen::JsValue::from_str(&Self::storage_key(key)),
                    &wasm_bindgen::JsValue::from_str(value),
                );
            }
        }
        cached
    }

    fn delete_secret(&self, key: &str) -> bool {
        #[allow(unused_mut)]
        let mut removed = self
            .bridge
            .secure_entries
            .lock()
            .map(|mut guard| guard.remove(key).is_some())
            .unwrap_or(false);
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(window) = web_sys::window()
                && let Ok(storage) = js_sys::Reflect::get(
                    &window,
                    &wasm_bindgen::JsValue::from_str("sessionStorage"),
                )
                && !storage.is_null()
                && !storage.is_undefined()
                && let Ok(rem_fn_val) =
                    js_sys::Reflect::get(&storage, &wasm_bindgen::JsValue::from_str("removeItem"))
                && let Ok(rem_fn) = rem_fn_val.dyn_into::<js_sys::Function>()
            {
                let _ = rem_fn.call1(
                    &storage,
                    &wasm_bindgen::JsValue::from_str(&Self::storage_key(key)),
                );
                removed = true;
            }
        }
        removed
    }
}

/// Web device telemetry adapter exposing Navigator platform, online/connection status, and battery level.
#[derive(Clone, Debug)]
pub struct WebDeviceCapabilities {
    bridge: Arc<WebBridgeState>,
}

impl WebDeviceCapabilities {
    pub fn new(bridge: Arc<WebBridgeState>) -> Self {
        Self { bridge }
    }
}

impl DeviceCapabilitiesBackend for WebDeviceCapabilities {
    fn device_info(&self) -> DeviceInfo {
        self.bridge.device_info()
    }

    fn network_status(&self) -> NetworkStatus {
        let cur = self.bridge.network_status();
        #[cfg(target_arch = "wasm32")]
        if cur == NetworkStatus::Unknown
            && let Some(window) = web_sys::window()
        {
            self.bridge
                .refresh_online_from_navigator(&window.navigator());
            return self.bridge.network_status();
        }
        cur
    }

    fn battery_state(&self) -> BatteryState {
        self.bridge.battery_state()
    }
}

/// In-memory virtual file registry staging bytes picked via browser `<input type="file">` or queued for download.
#[derive(Clone, Debug, Default)]
pub struct WebVirtualFiles {
    entries: Arc<Mutex<HashMap<PathBuf, Vec<u8>>>>,
    last_picked: Arc<Mutex<Vec<PathBuf>>>,
}

impl WebVirtualFiles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, path: impl Into<PathBuf>, bytes: Vec<u8>) -> PathBuf {
        let p = path.into();
        if let Ok(mut guard) = self.entries.lock() {
            guard.insert(p.clone(), bytes);
        }
        p
    }

    pub fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.entries.lock().ok().and_then(|g| g.get(path).cloned())
    }

    pub fn remove(&self, path: &Path) -> Option<Vec<u8>> {
        self.entries.lock().ok().and_then(|mut g| g.remove(path))
    }

    pub fn list(&self) -> Vec<PathBuf> {
        self.entries
            .lock()
            .map(|g| g.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn set_last_picked(&self, paths: Vec<PathBuf>) {
        if let Ok(mut guard) = self.last_picked.lock() {
            *guard = paths;
        }
    }

    pub fn take_last_picked(&self) -> Vec<PathBuf> {
        self.last_picked
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }
}

/// Format [`craftui_core::FileFilter`] extensions into an HTML `<input type="file" accept="...">` string.
pub fn file_filters_to_accept_attr(filters: &[craftui_core::FileFilter]) -> String {
    let mut parts = Vec::new();
    for filter in filters {
        for ext in &filter.extensions {
            let trimmed = ext.trim().trim_start_matches('.');
            if trimmed.is_empty() || trimmed == "*" {
                return String::new();
            }
            let token = format!(".{}", trimmed.to_ascii_lowercase());
            if !parts.contains(&token) {
                parts.push(token);
            }
        }
    }
    parts.join(",")
}

/// Browser file picker backed by hidden `<input type="file">`, `Blob` downloads (`<a download>`),
/// and [`WebVirtualFiles`] staging.
#[derive(Clone, Debug, Default)]
pub struct WebFileDialog {
    vfs: WebVirtualFiles,
}

impl WebFileDialog {
    pub fn new(vfs: WebVirtualFiles) -> Self {
        Self { vfs }
    }

    pub fn vfs(&self) -> &WebVirtualFiles {
        &self.vfs
    }

    /// Trigger a browser `<input type="file">` picker asynchronously, staging chosen file bytes
    /// into [`WebVirtualFiles`] and invoking `on_selected` with their virtual paths.
    #[cfg(target_arch = "wasm32")]
    pub fn pick_open_file_async(
        &self,
        request: &FileDialogRequest,
        on_selected: impl FnOnce(Vec<PathBuf>) + 'static,
    ) {
        use wasm_bindgen::JsCast;
        use wasm_bindgen::closure::Closure;
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            on_selected(Vec::new());
            return;
        };
        let Ok(el) = doc.create_element("input") else {
            on_selected(Vec::new());
            return;
        };
        let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() else {
            on_selected(Vec::new());
            return;
        };
        input.set_type("file");
        input.set_multiple(request.multiple);
        let accept = file_filters_to_accept_attr(&request.filters);
        if !accept.is_empty() {
            input.set_accept(&accept);
        }
        let _ = input.style().set_property("display", "none");
        if let Some(body) = doc.body() {
            let _ = body.append_child(&input);
        }

        let vfs = self.vfs.clone();
        let input_for_cb = input.clone();
        let on_selected = std::rc::Rc::new(std::cell::RefCell::new(Some(on_selected)));
        let cb = Closure::<dyn FnMut()>::new(move || {
            let vfs = vfs.clone();
            let input_el = input_for_cb.clone();
            let on_sel = on_selected.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let mut picked = Vec::new();
                if let Some(files) = input_el.files() {
                    let count = files.length();
                    for i in 0..count {
                        if let Some(file) = files.item(i) {
                            let name = file.name();
                            let vpath = PathBuf::from(format!("/uploads/{name}"));
                            if let Ok(buf_val) =
                                wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await
                            {
                                let bytes = js_sys::Uint8Array::new(&buf_val).to_vec();
                                vfs.insert(vpath.clone(), bytes);
                                picked.push(vpath);
                            }
                        }
                    }
                }
                vfs.set_last_picked(picked.clone());
                input_el.remove();
                if let Some(f) = on_sel.borrow_mut().take() {
                    f(picked);
                }
                wasm_runner::request_all_frames();
            });
        });
        input.set_onchange(Some(cb.as_ref().unchecked_ref()));
        cb.forget();
        input.click();
    }

    /// Trigger a browser `<a download>` for `bytes` with `file_name` and return its virtual path.
    #[cfg(target_arch = "wasm32")]
    pub fn trigger_download(&self, file_name: &str, bytes: &[u8]) -> Option<PathBuf> {
        use wasm_bindgen::JsCast;
        let window = web_sys::window()?;
        let doc = window.document()?;
        let arr = js_sys::Uint8Array::from(bytes);
        let parts = js_sys::Array::of1(&arr);
        let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).ok()?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).ok()?;
        let el = doc.create_element("a").ok()?;
        let anchor = el.dyn_into::<web_sys::HtmlAnchorElement>().ok()?;
        anchor.set_href(&url);
        anchor.set_download(file_name);
        let _ = anchor.style().set_property("display", "none");
        if let Some(body) = doc.body() {
            let _ = body.append_child(&anchor);
            anchor.click();
            anchor.remove();
        }
        let _ = web_sys::Url::revoke_object_url(&url);
        let vpath = PathBuf::from(format!("/downloads/{file_name}"));
        self.vfs.insert(vpath.clone(), bytes.to_vec());
        Some(vpath)
    }
}

impl FileDialogBackend for WebFileDialog {
    fn open_files(&self, #[allow(unused_variables)] request: &FileDialogRequest) -> Vec<PathBuf> {
        let staged = self.vfs.take_last_picked();
        if !staged.is_empty() {
            return staged;
        }
        #[cfg(target_arch = "wasm32")]
        self.pick_open_file_async(request, |_| {});
        Vec::new()
    }

    fn save_file(&self, request: &FileDialogRequest) -> Option<PathBuf> {
        let name = request
            .default_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("download.bin");
        let vpath = PathBuf::from(format!("/downloads/{name}"));
        #[cfg(target_arch = "wasm32")]
        if let Some(bytes) = self.vfs.read(&vpath) {
            return self.trigger_download(name, &bytes);
        }
        Some(vpath)
    }
}
