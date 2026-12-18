# Track A — Mobile (Android & iOS) & Web Bridge Remediation Spec

> Covers **`GAP-MOB-01` through `GAP-MOB-07`** across `crates/craftui-platform-android`, `crates/craftui-platform-ios`, `crates/craftui-platform-web`, and `tools/craftui-cli/src/platform/`.

---

## 1. `GAP-MOB-01` & `GAP-MOB-02`: Complete Android JNI Command & Inset Loop

### Current Root Cause
1. In `crates/craftui-platform-android/src/runtime.rs` (`run_android_app`), `host.bridge.drain_commands()` only dispatches `AndroidPlatformCommand::InvokeMethodChannel` via `forward_method_channel_to_kotlin`. All other variants (`RequestPermissions`, `OpenFileDialog`, `SaveFileDialog`, `TriggerHaptic`, `Share`, `SyncSecureKey`, `DeleteSecureKey`, `OpenAppSettings`) are either logged via `tracing::debug!` or dropped.
2. In `tools/craftui-cli/src/platform/android.rs`, `MainActivity.onCreate` computes `safe` and `ime` insets inside `ViewCompat.setOnApplyWindowInsetsListener` and stores `lastReportedInsetsKey`, but never forwards those values to Rust.

### Target Design

```mermaid
sequenceDiagram
    participant Rust as AndroidBridgeState / runtime.rs
    participant JNI as JNI Dispatch Helper
    participant KT as MainActivity.kt
    participant OS as Android Framework (SAF / ActivityResult / WindowInsets)

    Rust->>JNI: drain_commands() -> RequestPermissions / OpenFileDialog / Haptic / Share / Secret
    JNI->>KT: Call @JvmStatic / Activity methods on UI thread
    OS-->>KT: ActivityResult / WindowInsetsCompat
    KT->>Rust: nativeOnPermissionResults / nativeOnFileDialogResults / nativeOnWindowInsets
    Rust->>Rust: Update AndroidHost SafeArea + keyboard_inset + unblock Condvar
```

### Exact Implementation Tasks
1. **Unify JNI Dispatcher (`crates/craftui-platform-android/src/runtime.rs`):**
   - Extract `with_android_activity(app: &AndroidApp, f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<()>)` to avoid duplicating `vm.attach_current_thread` boilerplate.
   - Handle every `AndroidPlatformCommand` variant inside `drain_commands()`:
     - `RequestPermissions { request_id, manifest_permissions, .. }` -> call `MainActivity.requestCraftUiPermissions(long, String[])`.
     - `OpenAppSettings` -> call `MainActivity.openCraftUiAppSettings()`.
     - `TriggerHaptic(style)` -> call `MainActivity.triggerCraftUiHaptic(String)` (`"light"`, `"medium"`, `"heavy"`, `"selection"`, `"success"`, `"warning"`, `"error"`).
     - `Share(payload)` -> call `MainActivity.shareCraftUiContent(String?, String?)` (and support `payload.files` via `FileProvider` URIs + `Intent.EXTRA_STREAM`).
     - `OpenFileDialog { request_id, request }` -> call `MainActivity.openCraftUiDocuments(long, String[])` (converting `FileFilter.extensions` to MIME types) or `OpenDocumentTree` when `request.directory` is true.
     - `SaveFileDialog { request_id, request }` -> call `MainActivity.saveCraftUiDocument(long, String)`.
     - `SyncSecureKey` / `DeleteSecureKey` -> call `MainActivity.writeAppSecret` / `deleteAppSecret`.
2. **Forward WindowInsetsCompat (`tools/craftui-cli/src/platform/android.rs` & `crates/craftui-platform-android/src/services.rs`):**
   - Add `#[unsafe(no_mangle)] pub extern "system" fn Java_dev_craftui_app_MainActivity_nativeOnWindowInsets(...)` (and `AndroidHost::set_explicit_insets(top, right, bottom, left, ime_bottom)`).
   - In `MainActivity.kt`, inside `setOnApplyWindowInsetsListener`, invoke `nativeOnWindowInsets(safe.top, safe.right, safe.bottom, safe.left, ime.bottom)` whenever `key != lastReportedInsetsKey` and call `waker.wake()` on the Rust side so `SafeArea` and `keyboard_inset` reflow on the very next frame.
3. **Verify Activity `runOnUiThread`:** Ensure all Kotlin launchers (`permissionLauncher.launch`, `openFilesLauncher.launch`, `saveFileLauncher.launch`, `shareCraftUiContent`) wrap execution in `runOnUiThread { ... }` because `runtime.rs` invokes JNI from the native game loop thread.

---

## 2. `GAP-MOB-03`: Native Mobile Accessibility (TalkBack & VoiceOver)

### Current Root Cause
`craftui-a11y` models `A11yRole`, `A11yMetadata`, and `A11yAction`, but neither `craftui-platform-android` nor `craftui-platform-ios` translates the tree to OS assistive services.

### Target Architecture
1. **Shared Snapshot Diff (`crates/craftui-a11y`):**
   - Expose a platform-agnostic `A11yFlatNode` snapshot list (`id: u64`, `parent_id: Option<u64>`, `children: Vec<u64>`, `role: A11yRole`, `label`, `value`, `rect_px`, `flags: A11yFlags` [focusable, focused, checked, disabled, hidden]) generated whenever `WidgetTree` marks `DirtyFlags::A11Y`.
2. **Android TalkBack (`AccessibilityNodeProvider` + `ExploreByTouchHelper`):**
   - In `MainActivity.kt`, attach a transparent `View` overlay (or custom `AccessibilityDelegate` on `mSurfaceView`) backed by `AccessibilityNodeProvider`.
   - Implement `createAccessibilityNodeInfo(virtualViewId: Int)` fetching node metadata over JNI (`nativeGetA11yTreeJson()` or binary FFI buffer), populating `className`, `contentDescription`, `text`, `boundsInScreen`, `isClickable`, `isCheckable`, `isChecked`, `isFocused`.
   - Forward `performAction(virtualViewId, action, arguments)` (`ACTION_CLICK`, `ACTION_ACCESSIBILITY_FOCUS`, `ACTION_SET_TEXT`, `ACTION_SCROLL_FORWARD`/`BACKWARD`) to Rust `WidgetTree::handle_a11y_action`.
3. **iOS VoiceOver (`UIAccessibilityContainer`):**
   - Add C-ABI exports in `crates/craftui-platform-ios/src/ffi.rs`:
     - `craftui_ios_app_a11y_snapshot_json(app, out_buf, out_cap) -> i32`
     - `craftui_ios_app_a11y_activate(app, node_id) -> bool`
     - `craftui_ios_app_a11y_focus(app, node_id) -> bool`
   - In `CraftUIMetalView` (`ios.rs`), implement `isAccessibilityElement = false` and `accessibilityElements: [Any]?` returning cached `UIAccessibilityElement(accessibilityContainer: self)` instances with mapped `UIAccessibilityTraits` (`.button`, `.staticText`, `.adjustable`, `.selected`, `.notEnabled`), `accessibilityFrameInContainerSpace`, `accessibilityActivate()`, and `UIAccessibility.post(notification: .layoutChanged, argument: nil)` on diffs.

---

## 3. `GAP-MOB-04` & `GAP-MOB-06`: iOS `UITextInput`, Demand-Driven `CADisplayLink`, & Xcode Packaging

### Exact Implementation Tasks
1. **Upgrade `CraftUIViewController` to `UITextInput` (`tools/craftui-cli/src/platform/ios.rs`):**
   - Replace `UIKeyInput`-only conformance with `UITextInput` (paired with `UITextInputStringTokenizer`), maintaining a mirrored `CraftUITextPosition` / `CraftUITextRange`.
   - Wire `setMarkedText(_ markedText: String?, selectedRange: NSRange)` directly to `craftui_ios_app_set_marked_text` (already exported in `CraftUI.h`!) and `unmarkText()` to commit.
   - Implement `firstRect(for range: UITextRange)` and `caretRect(for position: UITextPosition)` by querying the focused `TextInput` bounds from Rust so iOS floating loupe, candidate bar, and autocorrect popovers anchor at the real cursor.
2. **Demand-Driven `CADisplayLink` Power Optimization:**
   - `IosAppHost::needs_display_link(animating)` already exists in `crates/craftui-platform-ios/src/host.rs`! Expose `craftui_ios_app_needs_display_link(const IosAppHost *app) -> bool` in `ffi.rs` and `CraftUI.h`.
   - In `CraftUIViewController.stepFrame`, set `link.isPaused = !craftui_ios_app_needs_display_link(app)` when idle, and unpause on `touchesBegan`, `insertText`, `viewDidLayoutSubviews`, or `DispatchQueue.main.async` waker callbacks.
3. **Real iOS Xcode Project & Simulator Build (`tools/craftui-cli/src/platform/ios.rs`):**
   - Emit a complete `CraftUI.xcodeproj/project.pbxproj` (or `project.yml` + `SwiftPM` wrapper) including `AppDelegate.swift` / `SceneDelegate.swift` (`@main`), bridging header `CraftUI.h`, `Assets.xcassets`, `Info.plist`, and link flags for `lib<crate>.a` + system frameworks (`Metal`, `QuartzCore`, `UIKit`, `Network`, `AVFoundation`, `UniformTypeIdentifiers`).
   - Add `craftui build --platform ios --simulator` targeting `aarch64-apple-ios-sim` + `xcodebuild -sdk iphonesimulator` so macOS CI compiles and boots the app in iOS Simulator.

---

## 4. `GAP-MOB-05` & `GAP-MOB-07`: Encrypted Secrets, Startup Hydration, File Pickers, & Multi-ABI

### 1. Secure Storage Hardening (`GAP-MOB-05`)
- **Android:** Replace plaintext `SharedPreferences("craftui_secure_cache")` in `android.rs` with `androidx.security:security-crypto` (`EncryptedSharedPreferences` + `MasterKey.Builder(context, MasterKey.DEFAULT_MASTER_KEY_ALIAS).setKeyScheme(AES256_GCM)`), or direct `android.security.keystore.KeyGenParameterSpec` AES-GCM encryption into `SharedPreferences`.
- **Startup Hydration (Android & iOS):**
  - Currently `AndroidSecureStorage::get_secret` and `IosSecureStorage::get_secret` only check an in-memory `HashMap`.
  - Add `nativeHydrateSecureEntries(keys: Array<String>, values: Array<String>)` on Android and `craftui_ios_app_hydrate_secret(app, key, val)` on iOS, called during `onCreate` / `viewDidLoad` so persisted secrets survive app restarts.

### 2. File Pickers on Web & iOS (`GAP-MOB-07`)
- **Web (`crates/craftui-platform-web/src/services.rs`):** Implement `WebFileDialog` using a hidden `<input type="file">` (setting `accept` from `FileFilter.extensions` and `multiple` from `request.multiple`) + `FileReader` / `Blob` staging into a virtual in-memory VFS (`WebVirtualFiles`) for `pick_open_file_async`, and `<a download>` + `Blob` URL trigger for `pick_save_file_async`.
- **iOS (`tools/craftui-cli/src/platform/ios.rs`):** Add `OpenFileDialog` / `SaveFileDialog` to `IosPlatformCommand`, handle via `UIDocumentPickerViewController(forOpeningContentTypes:)` / `forExporting:` in `CraftUIViewController`, and return security-scoped temporary copies via `craftui_ios_app_deliver_file_dialog_result`.

### 3. Multi-ABI Android Builds (`GAP-MOB-07`)
- Update `tools/craftui-cli/src/platform/android.rs` and `craftui build --platform android --abis arm64-v8a,armeabi-v7a,x86_64` to compile `aarch64-linux-android`, `armv7-linux-androideabi`, and `x86_64-linux-android` targets when `--abis` is specified, copying each `.so` into `jniLibs/<abi>/` and updating `abiFilters` dynamically.

---

## 5. Verification Checklist (Track A)
- [ ] Android emulator test: `Permissions` dialog, `OpenFileDialog` SAF picker, `Haptics`, `SafeArea` cutout/IME resize, and `EncryptedSharedPreferences` persist across `adb shell am force-stop` + relaunch.
- [ ] TalkBack smoke test: `uiautomator dump` / Accessibility inspector sees labeled `Button`, `TextInput`, `Switch` nodes with accurate bounds.
- [ ] macOS CI (`macos-latest`): `cargo build --target aarch64-apple-ios-sim` + `xcodebuild -scheme ... -destination 'platform=iOS Simulator,...' build` passes cleanly, including `UITextInput` and `UIAccessibilityContainer`.
- [ ] Web headless Chrome test: `<input type="file">` triggers `pick_open_file_async` callback without blocking main thread.
