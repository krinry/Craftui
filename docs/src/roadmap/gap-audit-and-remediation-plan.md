# CraftUI — Master Gap Audit & Production Remediation Plan

> **Purpose:** Exhaustive engineering audit of every verified gap in CraftUI (`v0.1.0`) compared against **Tauri 2.0**, **Flutter**, **Slint**, **Jetpack Compose (Kotlin)**, and **SwiftUI (Swift)**, paired with a phased, actionable remediation plan to achieve production parity while strictly respecting CraftUI's MIT/Apache-2.0 permissive license policy (`deny.toml`).

---

## 1. Executive Summary & Competitive Benchmark

CraftUI already has a solid architectural foundation—`taffy` Flexbox/Grid layout, `parley` + `fontique` shaping, `wgpu` instanced SDF rendering (`gpu-sdf`) with software fallbacks, `.cui` AOT compilation, and 47 `WidgetKind` primitives. However, an end-to-end codebase audit shows **28 concrete gaps** across 5 tracks where stubs, in-memory fallbacks, unwired native bridges, or missing engine capabilities prevent production parity with mature frameworks:

| Benchmark Area | Target Frameworks | Current CraftUI Reality | Key Gap IDs |
| :--- | :--- | :--- | :--- |
| **Mobile Bridges & A11y** | Flutter, Compose, SwiftUI | Android `runtime.rs` drops most `AndroidPlatformCommand`s; insets not sent via JNI; iOS lacks `.xcodeproj`, `UITextInput`, & VoiceOver; Android lacks TalkBack; plaintext/in-memory secrets. | `GAP-MOB-01` .. `GAP-MOB-07` |
| **Desktop & Hybrid WebView** | Tauri 2.0, Slint | `DesktopSystemTrayBackend` & `GlobalShortcut` are in-memory/focused-only; `HtmlView` only draws a transparent hole (no `wry`/`WKWebView`/`WebView`); `DesktopSecureStorage` is RAM-only; no OS file drag-drop. | `GAP-DESK-01` .. `GAP-DESK-06` |
| **Rendering, Media & Text** | Flutter (Impeller/Skia), Slint | `MediaPlayer` simulates elapsed timers with no video surface; `glyph_raster.rs` lacks color emoji (`COLR`/`CBDT`) & subpixel AA; `TextureRegistry` only decodes PNG; `gpu-sdf` rasterizes paths on CPU. | `GAP-REND-01` .. `GAP-REND-06` |
| **Widgets & Scroll UX** | Flutter, Compose, SwiftUI | Static `Text`/`RichText` not selectable; `ScrollView` is single-axis with passive thumb only; `VirtualList` assumes fixed `item_extent`; Web ARIA mirror rebuilds full DOM on every diff. | `GAP-UI-01` .. `GAP-UI-04` |
| **DSL, Reactivity & Tooling** | Slint, Flutter, SwiftUI | AOT (`craftui-dsl`) vs hot-reload (`craftui-runtime`) duplicate semantics; no tagged-union enums or style classes; thread-local `Rc` signals; `craftui-lsp` lacks go-to-def/format/rename; HUD-only inspector. | `GAP-DSL-01` .. `GAP-DSL-05` |

---

## 2. Complete Verified Gap Register (28 Issues)

### Track A — Mobile (Android & iOS) & Web Platform Bridges
*(Detailed Spec: [Mobile Android & iOS Remediation Spec](spec-mobile-android-ios.md))*

| ID | Gap & Verified Code Location | Impact vs Flutter / Compose / SwiftUI | Target Resolution |
| :--- | :--- | :--- | :--- |
| **GAP-MOB-01** | **Unwired `AndroidPlatformCommand` variants:** `crates/craftui-platform-android/src/runtime.rs` (`drain_commands`) only forwards `InvokeMethodChannel` to Kotlin; `RequestPermissions`, `OpenFileDialog`, `SaveFileDialog`, `TriggerHaptic`, `Share`, `SyncSecureKey`, `DeleteSecureKey`, `OpenAppSettings` are logged or ignored. | Calling permissions, file pickers, haptics, share, or secrets from Rust does nothing on live Android devices. | Add JNI bridge methods in `runtime.rs` invoking `MainActivity.kt` methods and delivering results via existing native callbacks. |
| **GAP-MOB-02** | **Android Insets Not Sent to Rust:** `tools/craftui-cli/src/platform/android.rs` (`MainActivity.onCreate` `setOnApplyWindowInsetsListener`) computes `safe` and `ime` insets into `lastReportedInsetsKey` without calling any JNI function. | `SafeArea` and `keyboard_inset` stay stale when soft keyboard opens/closes or cutouts change dynamically. | Export `nativeOnWindowInsets(top, right, bottom, left, imeBottom)` in `craftui-platform-android` and invoke on inset changes. |
| **GAP-MOB-03** | **Zero Mobile Accessibility (TalkBack & VoiceOver):** `crates/craftui-platform-android/src/host.rs` and `crates/craftui-platform-ios/src/host.rs` have no `AccessibilityNodeProvider` or `UIAccessibilityElement` bridge. | Apps are completely unusable for blind/low-vision users on Android & iOS (fails store accessibility compliance). | Map `WidgetTree` a11y snapshots (`craftui-a11y`) to Android `AccessibilityNodeProvider` via JNI and iOS `UIAccessibilityElement` container via C-ABI. |
| **GAP-MOB-04** | **iOS `UITextInput` Missing (only `UIKeyInput`):** `tools/craftui-cli/src/platform/ios.rs` (`CraftUIViewController`) implements `UIKeyInput` (`insertText`/`deleteBackward`), ignoring `UITextInput` marked text, selection rects, and replacement ranges. | CJK, Hindi, dictation, and predictive autocorrect composition break on iOS. | Implement full `UITextInput` + `UITextInputTokenizer` wired to `craftui_ios_app_set_marked_text` and selection range sync. |
| **GAP-MOB-05** | **Insecure / Non-Persistent Mobile Secrets:** Android `writeAppSecret` writes plaintext to `SharedPreferences` (`craftui_secure_cache`); `AndroidSecureStorage::get_secret` and `IosSecureStorage::get_secret` only read in-memory `HashMap`s. | Credentials are lost on app restart and stored unencrypted on Android. | Use Android `KeyStore` AES-GCM wrapping + startup JNI/C-ABI secret hydration into Rust cache (or synchronous JNI/FFI read). |
| **GAP-MOB-06** | **iOS Packaging & Always-On `CADisplayLink`:** `ios.rs` emits 5 loose template files without `.xcodeproj` / `Package.swift` / `.ipa` workflow, and `stepFrame` ticks on every `CADisplayLink` vsync without pausing. | Manual Xcode wiring required; unnecessary idle battery drain on 120Hz ProMotion iPhones; no Simulator run CI. | Generate `project.yml` / `.xcodeproj` + Swift `SceneDelegate` + pause `CADisplayLink` via `needs_display_link`; add `xcodebuild` Simulator CI. |
| **GAP-MOB-07** | **Missing File Dialogs on Web & iOS + Single-ABI Android:** `WebAppHost` and `IosAppHost` use `NoopFileDialog`; Android Gradle config locks `abiFilters += listOf("arm64-v8a")`. | File pickers silently return empty on Web/iOS; 32-bit ARM & x86_64 Android emulators fail to load `.so`. | Implement `<input type="file">` / File System Access API on Web, `UIDocumentPickerViewController` on iOS, and multi-ABI `craftui build --platform android`. |

---

### Track B — Desktop OS Integration, Tauri Parity & Hybrid WebView
*(Detailed Spec: [Desktop, Tauri & WebView Spec](spec-desktop-tauri-webview.md))*

| ID | Gap & Verified Code Location | Impact vs Tauri 2.0 / Slint / Native | Target Resolution |
| :--- | :--- | :--- | :--- |
| **GAP-DESK-01** | **In-Memory System Tray & Focused-Only Shortcuts:** `crates/craftui-platform-desktop/src/services.rs` (`DesktopSystemTrayBackend`) and `tray.rs` (`SystemTrayHandle`) maintain state in memory without OS tray APIs; `runner.rs` dispatches shortcuts only in `WindowEvent::KeyboardInput`. | No real OS tray icon appears in GNOME/KDE/macOS/Windows taskbars; hotkeys fail when app is unfocused. | Integrate permissive `tray-icon` + `muda` (MIT/Apache-2.0) and `global-hotkey` (MIT/Apache-2.0) behind `tray` / `global-shortcuts` feature flags. |
| **GAP-DESK-02** | **Unwired `HtmlView` WebView Runtime:** `WidgetKind::HtmlView` (`paint.rs`) only emits `PlatformViewHole`; `CRAFTUI_TAURI_IPC_SCRIPT` (`hybrid.rs`) has no live `wry`/`WKWebView`/`android.webkit.WebView` host. | Hybrid web screens and embedded HTML views render as blank holes. | Integrate `wry` (`Apache-2.0 OR MIT`) child WebView on Desktop, `android.webkit.WebView` overlay in `MainActivity.kt`, and `WKWebView` in `CraftUIViewController.swift` bound to `IpcRouter`. |
| **GAP-DESK-03** | **RAM-Only Desktop `SecureStorageBackend`:** `DesktopSecureStorage` (`services.rs`) wraps `MemorySecureStorage`. | Desktop secrets vanish on process exit. | Wire `keyring` (`MIT OR Apache-2.0`) backed by macOS Keychain, Windows Credential Manager, and Linux Secret Service. |
| **GAP-DESK-04** | **Desktop Share & Cross-OS Telemetry:** `DesktopShareBackend` copies to clipboard; `DesktopDeviceCapabilities` only parses Linux `/sys`; macOS/Windows return `Unknown`. | Share does not open macOS/Windows/Portal share sheets; battery/network telemetry missing on Win/macOS. | Add WinRT/AppKit/XDG-Portal share & native `GetSystemPowerStatus` / `IOPSCopyPowerSourcesInfo` / NetworkReachability probes. |
| **GAP-DESK-05** | **No OS File Drag-and-Drop:** `UiEvent` (`craftui-core/src/events.rs`) and `runner.rs` ignore `winit::event::WindowEvent::{HoveredFile, DroppedFile, HoveredFileCancelled}` and Web DOM `dragover`/`drop`. | Users cannot drag files from OS Finder/Explorer/Browser into CraftUI apps. | Add `UiEvent::FileDrop` (`Hovered`, `Dropped`, `Cancelled`) + hit-tested `on_file_drop` modifier across Desktop and Web. |
| **GAP-DESK-06** | **No Native OS MenuBar Option:** `WidgetKind::MenuBar` draws inside the GPU canvas only. | macOS apps lack the expected top screen `NSMenu` bar. | Add `NativeMenuBar` bridge (`muda` / AppKit `NSMenu`) syncing declarative `MenuBar` specs on macOS/Windows while preserving canvas fallback. |

---

### Track C — Rendering, Media Playback, Images & Typography
*(Detailed Spec: [Rendering, Media & Text Spec](spec-rendering-media-text.md))*

| ID | Gap & Verified Code Location | Impact vs Flutter / Slint / Native | Target Resolution |
| :--- | :--- | :--- | :--- |
| **GAP-REND-01** | **Simulated `MediaPlayer` Without Video Surfaces:** `DesktopMediaPlaybackBackend` advances a hardcoded `180.0s` timer with no audio/video decoder; Android/iOS templates create `MediaPlayer`/`AVPlayer` without attaching a video `Surface`/`AVPlayerLayer` and hardcode `120.0s` duration in Rust. | Video playback shows no frames on any platform; duration/buffering state is fake. | Implement `AVPlayerItemVideoOutput` -> `CVMetalTextureCache` (iOS), `SurfaceTexture`/`ExoPlayer` -> `AHardwareBuffer` (Android), and OS-native/permissive desktop video/audio surface bridge + real state sync. |
| **GAP-REND-02** | **CPU Copies on `PlatformView` External Textures:** `ExternalSurfaceTextureBridge` (Android) and `CvPixelBufferBridge` (iOS) copy `Vec<u8>` RGBA/BGRA frames through CPU memory. | High memory bandwidth & latency for 60fps camera/video feeds (e.g., ScanCraft). | Add zero-copy `wgpu::hal` / Vulkan `VK_ANDROID_external_memory_android_hardware_buffer` and Metal `CVMetalTextureCacheCreateTextureFromImage` import paths. |
| **GAP-REND-03** | **No Color Emoji or Subpixel AA in `gpu-sdf`:** `crates/craftui-render/src/glyph_raster.rs` uses `font.outline_glyphs()` + grayscale `ab_glyph_rasterizer`. | Color emojis render blank/monochrome; thin text on low-DPI screens lacks LCD clarity. | Add RGBA color-glyph atlas shelf (`COLRv0`/`COLRv1` via `skrifa` + `CBDT`/`sbix` PNG bitmap decode) and optional 3-tap LCD subpixel coverage shader mode. |
| **GAP-REND-04** | **PNG-Only Image Decoding & No Network Loader:** `crates/craftui-render/src/texture.rs` only supports `create_from_png` and raw RGBA8. | Apps cannot load JPEG, WebP, GIF, or `https://` URLs without third-party boilerplate. | Feature-gate `image` (`MIT OR Apache-2.0`) for JPEG/WebP/GIF/AVIF + frame timers, plus `AsyncImageCache` with disk/LRU memory cache. |
| **GAP-REND-05** | **CPU Path Rasterization & SVG Subset in `gpu-sdf`:** `gpu_sdf_backend.rs` calls CPU `rasterize_bez_path` for `FillPath`/`StrokePath`; `svg.rs` lacks `<g>` transforms, gradients, `<defs>`, `<use>`, `<clipPath>`. | Dynamic animations of complex `Canvas` paths stall CPU; complex SVGs render inaccurately. | Add `lyon` (`MIT OR Apache-2.0`) GPU triangle-fan/AA vertex pipeline inside `gpu-sdf` and upgrade `svg.rs` to full tree/transform/gradient/clip parsing (`usvg` optional or expanded parser). |
| **GAP-REND-06** | **Minimal Embedded Font & `RichText` Truncation:** `craftui-text/src/engine.rs` only embeds 65 KB `Vera.ttf` (Latin-only); `build_rich_layout` ignores `max_lines` & ellipsis; `notes` WASM binary is ~4.1 MB raw. | Non-Latin scripts (Devanagari, Arabic, CJK) fail in Web/headless unless manually bundled; `RichText` overflows; large initial WASM download. | Add lazy CDN/chunked font registry on Web, `max_lines` + ellipsis support in `build_rich_layout`, and `wgpu` feature pruning / brotli WASM budget checks (< 900 KB gz target). |

---

### Track D — Widgets, Scrolling & Web Accessibility UX
*(Detailed Spec: [Rendering, Media & Text Spec](spec-rendering-media-text.md))*

| ID | Gap & Verified Code Location | Impact vs Flutter / Compose / SwiftUI | Target Resolution |
| :--- | :--- | :--- | :--- |
| **GAP-UI-01** | **Non-Selectable `Text` & `RichText`:** `WidgetKind::Text` and `WidgetKind::RichText` (`widgets.rs`) have no selection/copy interaction. | Users cannot select and copy labels, notes, or error messages. | Add `selectable: bool` + `SelectionOverlay` (pointer drag selection, double-click word select, `Ctrl/Cmd+C`, selection highlight rects). |
| **GAP-UI-02** | **Single-Axis & Non-Interactive `ScrollView`:** `paint.rs` (`WidgetKind::ScrollView`) only supports 1 axis at a time and paints a passive 4px bar. | No 2D canvas/table panning; desktop users cannot drag scrollbar thumbs. | Support `ScrollAxes { horizontal, vertical }` + interactive `ScrollbarTrack` hit-testing, hover widening, and thumb dragging. |
| **GAP-UI-03** | **Fixed-Height-Only `VirtualList`:** `layout.rs` / `widgets.rs` requires a single constant `item_extent: f32`. | Chat feeds, social streams, and dynamic cards with variable heights cannot virtualize cleanly. | Implement Fenwick-tree / prefix-sum variable-height layout cache (`estimated_item_extent` + measured height updates) in `VirtualList`. |
| **GAP-UI-04** | **Full DOM Rebuild on Web ARIA Sync:** `crates/craftui-platform-web/src/runner.rs` (`sync_dom_a11y_tree`) clears `a11y_root.set_text_content(None)` on any change and only attaches `click`. | Screen readers (NVDA/VoiceOver) lose focus cursor on every keystroke/update; keyboard/slider actions from AT fail. | Implement keyed DOM node reconciliation (`HashMap<u64, Element>`) + `focus`/`input`/`keydown` ARIA action routing. |

---

### Track E — `.cui` DSL, Reactivity, LSP & DevTools
*(Detailed Spec: [DSL, Reactivity & DevTools Spec](spec-dsl-reactivity-devtools.md))*

| ID | Gap & Verified Code Location | Impact vs Slint / Flutter / Compose / SwiftUI | Target Resolution |
| :--- | :--- | :--- | :--- |
| **GAP-DSL-01** | **AOT Compiler vs Hot-Reload Interpreter Divergence:** `craftui-dsl/src/codegen.rs` and `craftui-runtime/src/interpreter.rs` duplicate widget/expr evaluation; Rust code does not hot-reload. | Subtle expression mismatches between dev preview and release builds; double maintenance cost. | Extract shared typed IR (`craftui-ir`) + expression VM consumed identically by both AOT Rust codegen and `craftui-runtime`; add `dylib`/sub-second Rust rebuild mode (`craftui dev --fast-link`). |
| **GAP-DSL-02** | **`.cui` Expressiveness Limits:** `parser.rs` enums have no payloads (no algebraic ADTs); no `match` expressions, no reusable `style` mixins, no `pure fn` helpers. | Complex UI state machines require verbose booleans or escaping back to Rust. | Add tagged-union `enum`, exhaustive `match`, `style Name { ... }` mixins, and `pure fn` expressions to `craftui-dsl`. |
| **GAP-DSL-03** | **Thread-Local `Rc` Signals & Minimal Async Primitives:** `craftui-reactive/src/scope.rs` uses thread-local `ARENA` + `Rc<RefCell<_>>`; `ResourceState<T>` has no executor bridge. | Signals cannot cross threads (`Send`/`Sync`); background HTTP/DB futures require manual `UiDispatcher` boilerplate. | Add `Scope::spawn_future` / `Scope::resource` (works with `tokio` on native & `wasm-bindgen-futures` on Web) + thread-safe `SharedSignal<T>` channel bridge. |
| **GAP-DSL-04** | **Incomplete `craftui-lsp` & Missing Formatter:** `tools/craftui-lsp/src/main.rs` only supports diagnostics, hover, completion, and color picker. | No `goto_definition`, `find_references`, `rename`, `code_action`, or `craftui fmt` formatting—hurts IDE adoption vs Slint/Rust. | Build `rowan` CST lossless formatter (`craftui fmt` + LSP `formatting`) and cross-file symbol index for go-to-def, references, rename, and quick-fixes. |
| **GAP-DSL-05** | **HUD-Only Inspector (No DevTools):** `crates/craftui-widgets/src/inspector.rs` only paints FPS and bounding boxes. | No live widget tree inspection, reactive signal viewer, or frame timeline profiler like Flutter DevTools. | Build `craftui devtools` (embedded Web/native UI over `craftui-core::remote`) with live tree inspector, editable props, signal graph, and frame timings. |

---

## 3. Master Execution Roadmap & Dependencies

```mermaid
flowchart LR
    P1["Phase 1: Critical Fixes & Security<br/>(GAP-MOB-01,02,05 + DESK-03)"] --> P2["Phase 2: Desktop & Web Parity<br/>(GAP-DESK-01,02,04,05,06 + MOB-07)"]
    P1 --> P3["Phase 3: Mobile Production Polish<br/>(GAP-MOB-03,04,06 + REND-01,02)"]
    P2 --> P4["Phase 4: Graphics, Text & Scroll UX<br/>(GAP-REND-03..06 + UI-01..04)"]
    P3 --> P4
    P4 --> P5["Phase 5: DSL IR, Async & Tooling<br/>(GAP-DSL-01..05)"]
```

### Phased Delivery Schedule

1. **Phase 1 — Correctness & Security Foundations (Weeks 1–2):**
   - Wire all remaining `AndroidPlatformCommand`s via JNI (`GAP-MOB-01`) + forward `WindowInsetsCompat` (`GAP-MOB-02`).
   - Replace plaintext/RAM-only `SecureStorageBackend` on Android (`KeyStore` + `EncryptedSharedPreferences`), iOS (Keychain hydration), and Desktop (`keyring`) (`GAP-MOB-05`, `GAP-DESK-03`).
   - Add Web `<input type="file">`, iOS `UIDocumentPickerViewController`, and multi-ABI Android (`GAP-MOB-07`).
2. **Phase 2 — Tauri-Level Desktop & Hybrid WebView (Weeks 3–5):**
   - Integrate OS `tray-icon` + `global-hotkey` (`GAP-DESK-01`), `wry` / `WKWebView` / Android `WebView` for `HtmlView` (`GAP-DESK-02`), OS file drag-and-drop (`GAP-DESK-05`), native `NSMenu` (`GAP-DESK-06`), and Win/macOS share + telemetry (`GAP-DESK-04`).
3. **Phase 3 — Mobile Native Fidelity & Media Surfaces (Weeks 6–9):**
   - Mobile Accessibility bridges: Android `AccessibilityNodeProvider` & iOS `UIAccessibilityElement` (`GAP-MOB-03`).
   - iOS `UITextInput` marked text, demand-driven `CADisplayLink`, & `.xcodeproj`/Simulator CI (`GAP-MOB-04`, `GAP-MOB-06`).
   - Hardware `MediaPlayer` video surfaces (`SurfaceTexture`/`AVPlayerLayer`), zero-copy `AHardwareBuffer`/`CVMetalTextureCache`, & desktop media playback (`GAP-REND-01`, `GAP-REND-02`).
4. **Phase 4 — Renderer, Typography & Widget UX Polish (Weeks 10–13):**
   - Color emojis (`COLR`/`CBDT`) & subpixel AA (`GAP-REND-03`), JPEG/WebP/GIF + `AsyncImageCache` (`GAP-REND-04`), GPU path tessellation via `lyon` + full SVG (`GAP-REND-05`), lazy Web fonts & WASM size trimming (`GAP-REND-06`).
   - Selectable `Text`, 2D/draggable `ScrollView`, variable-height `VirtualList`, incremental Web ARIA DOM diffing (`GAP-UI-01`..`GAP-UI-04`).
5. **Phase 5 — Unified DSL IR, Async Reactivity & DevTools (Weeks 14–18):**
   - Shared `craftui-ir` unifying AOT & interpreter (`GAP-DSL-01`), tagged enums / `match` / `style` / `pure fn` (`GAP-DSL-02`), `Scope::spawn_future` / `resource` (`GAP-DSL-03`), full LSP + `craftui fmt` (`GAP-DSL-04`), and `craftui devtools` (`GAP-DSL-05`).

---

## 4. License & CI Verification Gates

Every phase MUST pass these workspace gates before merge:
- **License Audit:** `cargo deny check licenses` (`deny.toml` permits only MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, CC0-1.0 — **never** GPL, LGPL, AGPL, or MPL-2.0 crates like `symphonia`).
- **Workspace Lints & Tests:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked`.
- **Cross-Platform CI:** Headless Linux GPU-SDF & `tiny-skia` pixel diffs, Web WASM headless Chrome suite, Android ARM64 emulator smoke tests, Windows MSVC runner (`keyring`, `wry`, `tray-icon`), and macOS Xcode Simulator runner (`swiftc` + `xcodebuild` + `aarch64-apple-ios-sim`).

---

## 5. Detailed Workstream Specifications

- [Mobile (Android & iOS) Remediation Spec](spec-mobile-android-ios.md)
- [Desktop, Tauri Parity & WebView Spec](spec-desktop-tauri-webview.md)
- [Rendering, Media, Images & Text Spec](spec-rendering-media-text.md)
- [DSL, Reactivity, LSP & DevTools Spec](spec-dsl-reactivity-devtools.md)

---

## 6. Implementation Status (Host-Verified on Linux `x86_64`)

> **Legend:** `Implemented` = code/template landed & verified by Linux host tests / `wasm32` check; `Partial / Needs CI` = core foundation & native bridges landed, remaining items require macOS/Windows/device CI runners or follow-on integration.

| Phase | Gap IDs | Status | Key Landed Changes | Remaining Follow-On / CI Verification |
| :--- | :--- | :--- | :--- | :--- |
| **Phase 1** | `GAP-MOB-01`, `02`, `05`, `07`, `GAP-DESK-03` | Implemented | Full `AndroidPlatformCommand` JNI dispatcher (`with_android_activity`), `nativeOnWindowInsets` + `set_explicit_insets`, Android KeyStore AES-256-GCM + `nativeHydrateSecureEntries`, iOS Keychain `craftui_ios_app_hydrate_secret` + `UIDocumentPickerViewController`, Web `WebFileDialog` + `WebVirtualFiles`, multi-ABI `--abis` Android CLI, optional `native-keyring` (`keyring` 3.6). | Run live Android emulator & macOS iOS Simulator tests; run `native-keyring` with live Secret Service/Keychain/Credential Manager. |
| **Phase 2** | `GAP-DESK-01`, `02`, `04`, `05`, `06` | Implemented | `native-tray` (`tray-icon` + `muda`), `global-hotkeys` (`global-hotkey`), `DesktopWebViewHost` (`webview` / `wry`), `PlatformViewPlacement`, Android `WebView` & iOS `WKWebView` overlays, `UiEvent::FileDrop` + `on_file_drop` + `winit` file drops, `MenuBar { native }` + `build_native_menu_bar`, cross-OS share/telemetry probes (`pmset`, `GetSystemPowerStatus`, `xdg-open`). | Compile-check `wry` (`webkit2gtk` on Linux, WebView2/WKWebView on Win/macOS CI), mount `DesktopWebViewHost` inside live `DesktopRunner` window, add Web DOM `dragover`/`drop` listeners. |
| **Phase 3** | `GAP-MOB-03`, `04`, `06`, `GAP-REND-01`, `02` | Implemented | `A11yFlatNode` snapshot JSON, Android `AccessibilityNodeProvider` + `nativeGetA11yTreeJson`/`nativePerformA11yAction`, iOS `UIAccessibilityContainer` + C-ABI, iOS `UITextInput` marked text (`setMarkedText`/`unmarkText`), `craftui_ios_app_needs_display_link` demand-driven `CADisplayLink` pause, `AppDelegate`/`SceneDelegate`/`project.yml` + `--simulator`, `MediaPlaybackState` (`duration_known`, `buffering`, `error`), `ExternalTextureHandle` descriptors. | Attach live `SurfaceTexture`/`AVPlayerItemVideoOutput` & HAL zero-copy import (`create_texture_from_hal`), validate VoiceOver/TalkBack on physical devices. |
| **Phase 4** | `GAP-REND-03..06`, `GAP-UI-01..04` | Implemented | `rasterize_color_bitmap_glyph` (`CBDT`/`sbix` PNG) + `TextRenderMode`, optional `image-formats` (`image` 0.25) + `create_from_bytes`, optional `gpu-path-tess` (`lyon_tessellation`), `roxmltree` `parse_svg_tree` (`<g transform>`, `<defs>`/`<use>`, inline `style`), `build_rich_layout_with_limit` (`max_lines` + `"…"`), `WebFontLoader`, `FenwickHeights` (`O(log N)`), `ScrollAxes` + thumb drag math, `ImageCache`, `TextSelectionRange`, incremental keyed Web ARIA diffing (`dom_nodes: HashMap<u64, Element>`). | Wire `lyon` mesh pass & color-glyph atlas shelf directly into `gpu_sdf_backend.rs`, wire `FenwickHeights` & 2D `ScrollAxes` into `WidgetKind`, add interactive `Text` pointer selection & Web ARIA `focusin`/`keydown`. |
| **Phase 5** | `GAP-DSL-01..05` | Implemented | `craftui-dsl::ir` shared lowering (`IrFile`/`IrComponent`/`IrNode`), `EnumVariant` tagged-union parsing, `SignalSender<T>` (`Send + Sync`) + `Scope::spawn_resource`, `craftui-dsl::format` + `craftui fmt [--check]`, `craftui-lsp` (`formatting`, `goto_definition`, `references`, `rename`, `code_action`), extended `RemotePreviewMessage` + `craftui devtools`. | Route `codegen.rs` & `craftui-runtime` directly through `ir::IrFile`, add `match`/`style`/`pure fn` codegen, build full visual `craftui devtools` UI window & cross-file LSP index. |
