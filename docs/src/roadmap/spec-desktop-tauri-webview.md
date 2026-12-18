# Track B — Desktop OS Integration, Tauri Parity & Hybrid WebView Spec

> Covers **`GAP-DESK-01` through `GAP-DESK-06`** across `crates/craftui-core`, `crates/craftui-platform-desktop`, `crates/craftui-widgets`, `tools/craftui-cli/src/platform/android.rs`, and `tools/craftui-cli/src/platform/ios.rs`.

---

## 1. `GAP-DESK-01`: Real OS System Tray & Global Hotkeys

### Current Root Cause
- `DesktopSystemTrayBackend` (`crates/craftui-platform-desktop/src/services.rs`) and `SystemTrayHandle` (`crates/craftui-platform-desktop/src/tray.rs`) store `tooltip`, `visible`, `menu`, and `shortcuts` purely in Rust `Mutex`/`RefCell` memory.
- `runner.rs` (`WindowEvent::KeyboardInput`) checks `self.tray.dispatch_key_event(&ke)`, which only triggers when a CraftUI `winit` window currently holds OS focus.

### Target Architecture (100% Permissive Crates — `MIT OR Apache-2.0`)
- Add optional features in `crates/craftui-platform-desktop/Cargo.toml`:
  - `native-tray = ["dep:tray-icon", "dep:muda"]`
  - `global-hotkeys = ["dep:global-hotkey"]`
  *(All three crates—`tray-icon`, `muda`, `global-hotkey` from Tauri's `tauri-apps` org—are dual-licensed `Apache-2.0 OR MIT`, passing `deny.toml`.)*

```mermaid
flowchart LR
    API["SystemTrayHandle / SystemTrayBackend"] -->|"muda::Menu + tray_icon::TrayIcon"| OS_TRAY["OS Tray (StatusNotifierItem / NSStatusBar / Shell_NotifyIcon)"]
    API -->|"global_hotkey::GlobalHotKeyManager"| OS_KEY["OS Global Hotkeys (X11 / Wayland Portal / CGEvent / RegisterHotKey)"]
    OS_TRAY -->|"TrayIconEvent / MenuEvent"| PROXY["EventLoopProxy(DesktopUserEvent)"]
    OS_KEY -->|"GlobalHotKeyEvent"| PROXY
    PROXY --> RUNNER["DesktopRunner (Window Show/Hide & Callbacks)"]
```

### Exact Implementation Tasks
1. **Desktop Event Loop Pump (`crates/craftui-platform-desktop/src/events.rs`, `runner.rs`):**
   - Extend `DesktopUserEvent` with `TrayMenuClicked(String)` and `GlobalHotkeyFired(u32)`.
   - On `DesktopRunner::resumed`, spawn lightweight event forwarders (or poll `tray_icon::menu::MenuEvent::receiver()` / `GlobalHotKeyEvent::receiver()` via `tray-icon`/`global-hotkey` event handlers registered with `EventLoopProxy::send_event`).
2. **Real `SystemTrayHandle` Backing (`crates/craftui-platform-desktop/src/tray.rs`):**
   - Maintain `Option<tray_icon::TrayIcon>` + `muda::Menu` synchronized whenever `set_tooltip`, `set_visible`, `set_icon` (RGBA -> `tray_icon::Icon`), or `set_menu` is called.
   - Map `TrayMenuItem` (`id`, `label`, `enabled`, `checked`, `is_separator`) to `muda::{MenuItem, CheckMenuItem, PredefinedMenuItem::separator()}` and store `muda::MenuId -> item_id` mapping.
   - Keep `SystemTrayHandle::in_memory()` unchanged so headless CI tests without a display server continue to work deterministically.
3. **OS-Wide `GlobalHotKeyManager` (`crates/craftui-platform-desktop/src/tray.rs`):**
   - Convert CraftUI `(Modifiers, KeyCode)` (`GlobalShortcut`) into `global_hotkey::hotkey::HotKey`.
   - Register via `GlobalHotKeyManager::new()` when a display server is active, falling back gracefully on headless CI or Wayland sessions where global shortcuts require XDG GlobalShortcuts portal.

---

## 2. `GAP-DESK-02`: Live Embedded WebView Runtime (`HtmlView` + `CRAFTUI_TAURI_IPC_SCRIPT`)

### Current Root Cause
- `crates/craftui-core/src/hybrid.rs` defines `WebViewSource`, `ScreenMode`, `IpcRouter`, and `CRAFTUI_TAURI_IPC_SCRIPT` (`window.craftui` + `window.__TAURI__`), and `WidgetKind::HtmlView` exists in `craftui-widgets`.
- However, `WidgetTree::paint` (`paint.rs`) only pushes `PaintCommand::PlatformViewHole`, and **no platform crate** creates or positions an actual OS WebView (`wry`, `WKWebView`, `android.webkit.WebView`).

### Target Architecture
| Platform | WebView Engine | Embedding Mechanism | IPC Channel Wiring |
| :--- | :--- | :--- | :--- |
| **Desktop (Win/macOS/Linux)** | `wry` (`Apache-2.0 OR MIT`) | `WebViewBuilder::new_as_child(&window)` positioned to `HtmlView` layout rect (`set_bounds`) | `with_initialization_script(CRAFTUI_TAURI_IPC_SCRIPT)` + `with_ipc_handler` -> `IpcRouter::dispatch_json` |
| **Android** | `android.webkit.WebView` | `FrameLayout` overlay above `GameActivity` `SurfaceView` positioned via `LayoutParams` | `@JavascriptInterface` `"craftui_native"` -> `MainActivity` -> JNI `nativeOnWebIpc` -> `IpcRouter` |
| **iOS** | `WebKit.WKWebView` | `WKWebView` subview over `CraftUIMetalView` positioned to `HtmlView` rect | `WKUserScript` + `WKScriptMessageHandler` (`"craftui"`) -> C-ABI -> `IpcRouter` |
| **Web (WASM)** | `<iframe>` / DOM container | Positioned `HtmlIFrameElement` (`src` or `srcdoc`) synced over `<canvas>` | `window.postMessage` bridge to `IpcRouter` |

### Exact Implementation Tasks
1. **Emit Positioned `PlatformViewRect`s (`crates/craftui-widgets/src/tree/paint.rs`):**
   - Alongside `PaintCommand::PlatformViewHole { id, rect }`, return a per-frame `Vec<PlatformViewPlacement { id, rect, clip_rect, visible, kind }>` from `WidgetTree::take_platform_view_placements()`.
   - When an `HtmlView` is hidden, clipped to zero, or unmounted, mark `visible: false` so the native WebView hides cleanly instead of floating over modals/drawers.
2. **Desktop `wry` Host (`crates/craftui-platform-desktop/src/webview.rs`):**
   - Gate behind feature `webview = ["dep:wry"]`.
   - Manage `HashMap<PlatformViewId, wry::WebView>` per `DesktopWindowState`.
   - Sync `WebViewSource` (`Url`, `Html`, `BundledAsset`) and bounds on every layout change; execute `window.craftui.__on_response(...)` / `__on_event(...)` via `webview.evaluate_script(...)` on IPC completion.
3. **Android `WebView` Overlay (`tools/craftui-cli/src/platform/android.rs`):**
   - Replace the empty comments in `showWebView()` / `hideWebView()` with an actual `android.webkit.WebView` added to `window.decorView` (or `GameActivity`'s root `FrameLayout`) with `settings.javaScriptEnabled = true`, `addJavascriptInterface(..., "craftui_native")`, and `loadUrl`/`loadDataWithBaseURL`.
4. **iOS `WKWebView` Subview (`tools/craftui-cli/src/platform/ios.rs`):**
   - Add `WKWebView` lifecycle management in `CraftUIViewController.swift`, injecting `CRAFTUI_TAURI_IPC_SCRIPT` via `WKUserContentController` and registering `WKScriptMessageHandler` `"craftui"`.

---

## 3. `GAP-DESK-03` & `GAP-DESK-04`: OS Keyring, Native Share Sheet & Win/macOS Telemetry

### 1. Persistent `DesktopSecureStorage` (`GAP-DESK-03`)
- Gate `keyring = { version = "3", features = ["apple-native", "windows-native", "sync-secret-service"] }` (license: `MIT OR Apache-2.0`) behind `native-keyring` in `crates/craftui-platform-desktop/Cargo.toml`.
- Implement `DesktopSecureStorage` using `keyring::Entry::new(&service_name, key)` (`get_password`, `set_password`, `delete_credential`), falling back to `MemorySecureStorage` only when running in headless CI without a keyring daemon (`DBUS_SESSION_BUS_ADDRESS` unset on Linux or `cfg!(test)`).

### 2. Cross-OS Share & Device Telemetry (`GAP-DESK-04`)
- **macOS `ShareBackend`:** Invoke `NSSharingServicePicker` via `objc2-app-kit` attached to the active `NSWindow`'s `contentView` (falling back to clipboard only if headless).
- **Windows `ShareBackend`:** Invoke `IDataTransferManagerInterop::ShowShareUIForWindow` via `windows-sys` / WinRT COM interop for the active HWND.
- **Linux `ShareBackend`:** Attempt XDG Desktop Portal `org.freedesktop.portal.OpenURI` / `Email` or file-manager reveal for file payloads before falling back to clipboard.
- **macOS & Windows `DeviceCapabilitiesBackend`:**
  - **Windows (`windows-sys`):** Use `GetSystemPowerStatus` for `BatteryState` (`BatteryLifePercent`, `ACLineStatus`) and `InternetGetConnectedState` / `GetAdaptersAddresses` (`IF_TYPE_IEEE80211` vs `IF_TYPE_ETHERNET_CSMACD`) for `NetworkStatus`, plus `RtlGetVersion` for `os_version`.
  - **macOS (`IOKit` / `SystemConfiguration`):** Use `IOPSCopyPowerSourcesInfo` + `IOPSGetPowerSourceDescription` for `BatteryState` and `SCNetworkReachability` for `NetworkStatus`.

---

## 4. `GAP-DESK-05` & `GAP-DESK-06`: OS File Drag-and-Drop & Native MenuBar

### 1. OS File Drag-and-Drop (`GAP-DESK-05`)
- **Core Event Model (`crates/craftui-core/src/events.rs`):**
  ```rust
  pub enum FileDropPhase { Hovered, Dropped, Cancelled }
  pub struct FileDropEvent {
      pub phase: FileDropPhase,
      pub paths: Vec<PathBuf>,
      pub position: Point,
  }
  ```
  Add `UiEvent::FileDrop(FileDropEvent)` and `on_file_drop` callback on `WidgetNode` / `DropTarget` / `.cui` schema (`validator.rs`, `codegen.rs`, `interpreter.rs`).
- **Platform Wiring:**
  - **Desktop (`runner.rs`):** Handle `winit::event::WindowEvent::{HoveredFile, HoveredFileCancelled, DroppedFile}`, tracking `state.cursor_pos` and batched paths into `UiEvent::FileDrop`.
  - **Web (`crates/craftui-platform-web/src/runner.rs`):** Attach `dragover` (`preventDefault`) and `drop` listeners on `<canvas>` exposing dropped file metadata/bytes.

### 2. Native OS MenuBar Option (`GAP-DESK-06`)
- Extend `WidgetKind::MenuBar` with `native: bool` (default `true` on macOS when `native-tray`/`muda` is active, optional on Windows/Linux).
- On macOS, sync `MenuBar` definitions into `muda::Menu::init_for_nsapp()` so the menu bar sits in the macOS top system bar (`Cmd+Q`, `About`, `File`, `Edit`), while dispatching `on_select("Menu/Item")` uniformly into the `WidgetTree` callback.

---

## 5. Verification Checklist (Track B)
- [ ] `cargo deny check licenses` passes after adding `tray-icon`, `muda`, `global-hotkey`, `wry`, and `keyring`.
- [ ] Desktop integration test: `DesktopSecureStorage` round-trips a secret via mock/OS keyring; `UiEvent::FileDrop` routes to hit-tested `DropTarget`.
- [ ] Live Desktop smoke test: `HtmlView` renders local HTML + executes `window.__TAURI__.core.invoke("device_info")` returning real JSON from `IpcRouter`.
- [ ] Windows & macOS CI runners compile all Win32/AppKit/IOKit/WebView bridges with `-D warnings`.
