# Track C & D — Rendering, Media Surfaces, Text & Scroll/Widget UX Spec

> Covers **`GAP-REND-01` through `GAP-REND-06`** and **`GAP-UI-01` through `GAP-UI-04`** across `crates/craftui-render`, `crates/craftui-text`, `crates/craftui-widgets`, `crates/craftui-platform-*`, and `tools/craftui-cli/src/platform/`.

---

## 1. `GAP-REND-01` & `GAP-REND-02`: Real Video/Audio Playback & Zero-Copy External Textures

### Current Root Cause
- `DesktopMediaPlaybackBackend` (`crates/craftui-platform-desktop/src/services.rs`) hardcodes `duration_secs: 180.0` and only advances `Instant::now()` elapsed time—no audio or video decoding occurs.
- Android `MainActivity.kt` (`android.rs`) and iOS `CraftUIMethodChannelRouter` (`ios.rs`) instantiate `MediaPlayer`/`AVPlayer` without binding a video output surface (`Surface` / `AVPlayerLayer` / `AVPlayerItemVideoOutput`), while `AndroidExoPlayerBackend` & `IosAvPlayerBackend` hardcode `duration_secs: 120.0` on the Rust side.
- `ExternalSurfaceTextureBridge` (`android/input.rs`) and `CvPixelBufferBridge` (`ios/types.rs`) copy `Vec<u8>` RGBA/BGRA buffers on CPU.

### Target Architecture (Strict `deny.toml` Permissive Licensing)
> **License Guardrail:** Do NOT bundle `symphonia` (`MPL-2.0`) or FFmpeg (`LGPL`/`GPL`). Use **OS-native media APIs** on every platform (zero license bloat and hardware-accelerated H.264/HEVC/AV1 decoding).

| Platform | Native Media Engine | Video Composition Path | Real Telemetry Back-Channel |
| :--- | :--- | :--- | :--- |
| **Android** | `androidx.media3:media3-exoplayer` (Apache-2.0) or `MediaPlayer` | `SurfaceTexture` -> `ImageReader` / `AHardwareBuffer` -> `wgpu` Vulkan external texture (zero-copy) or `SurfaceView` hole-punch | `onPlaybackStateChanged` -> JNI `nativeOnMediaTelemetry(id, posMs, durMs, playing, buffering)` |
| **iOS / macOS** | `AVFoundation.AVPlayer` | `AVPlayerItemVideoOutput` -> `CVPixelBuffer` -> `CVMetalTextureCacheCreateTextureFromImage` -> `wgpu` Metal `Texture::from_hal` | `addPeriodicTimeObserver` + `item.duration` -> C-ABI `craftui_ios_app_push_media_state` |
| **Windows** | Win32 `IMFMediaEngine` (Media Foundation) | DirectX11/DX12 shared `ID3D11Texture2D` handle -> `wgpu` DX12 texture | `MF_MEDIA_ENGINE_EVENT_TIMEUPDATE` / `DURATIONCHANGE` |
| **Linux Desktop** | Out-of-process GStreamer/PipeWire helper or `WebKit`/`wry` media surface / `minimp3`/`lewton` (MIT/BSD) audio | Shared DMA-BUF / `PixelBufferHandle` upload | IPC state messages |
| **Web (WASM)** | HTML5 `<video>` / `<audio>` element | `copyExternalImageToTexture` (WebGPU) / `texImage2D` (WebGL2) | `timeupdate`, `loadedmetadata`, `ended` DOM listeners |

### Exact Implementation Tasks
1. **Replace Hardcoded Durations (`crates/craftui-core/src/platform.rs`, `craftui-platform-*`):**
   - Add `duration_secs: Option<f32>` (or `0.0` until `loadedmetadata`), `buffering: bool`, and `error: Option<String>` to `MediaPlaybackState`.
   - Remove simulated elapsed-time loops from `AndroidExoPlayerBackend` and `IosAvPlayerBackend` when connected to a live bridge; drive `MediaPlaybackState` from real native callbacks.
2. **Zero-Copy External Texture Import (`crates/craftui-render/src/texture.rs` & `gpu_sdf_backend.rs`):**
   - Add `ExternalTextureHandle` wrapping platform-specific GPU handles (`#[cfg(target_os = "ios")] CVMetalTextureRef`, `#[cfg(target_os = "android")] AHardwareBuffer *`).
   - Use `wgpu::Device::create_texture_from_hal` (Metal / Vulkan) when zero-copy extensions are available, retaining `PixelBufferHandle::replace_rgba` as a deterministic fallback on older GPUs.

---

## 2. `GAP-REND-03`: Color Emoji (`COLR`/`CBDT`/`sbix`) & Subpixel AA in `gpu-sdf`

### Current Root Cause
`crates/craftui-render/src/glyph_raster.rs` (`rasterize_glyph`) only calls `font.outline_glyphs().get(gid)` and `ab_glyph_rasterizer`, which only supports monochrome vector outlines. Color emojis and bitmap glyph tables fail to rasterize, and LCD subpixel AA is absent.

### Target Architecture
1. **Dual-Atlas Shelf in `GpuSdfBackend` (`crates/craftui-render/src/gpu_sdf_backend.rs` & `sdf_quad.wgsl`):**
   - Keep the existing `R8`/`RGBA8` coverage atlas for normal monochrome glyphs (`kind == 2`, tinted by `color0` in shader).
   - Add a **Color Glyph path** (`kind == 5` in `sdf_quad.wgsl`, or flag bit in `params.y`) that samples premultiplied RGBA color directly from the atlas without tinting by `color0` (multiplied only by `opacity * clip_cov`).
2. **Color Glyph Rasterization (`crates/craftui-render/src/glyph_raster.rs`):**
   - Check `font.color_glyphs().get(gid)` (`skrifa::color::ColorGlyphFormat`) for `COLRv0`/`COLRv1`: replay `ColorPainter` layers using `skrifa` + `ab_glyph_rasterizer`/`tiny-skia` into an RGBA8 `RasterizedMask { is_color: true, rgba: Vec<u8> }`.
   - Fallback to `skrifa` `bitmap_strikes()` (`CBDT`/`CBLC` / `sbix` embedded PNGs) and decode via the `png` crate into premultiplied RGBA8 scaled to `font_size_px`.
3. **Optional Subpixel LCD Antialiasing:**
   - Add `TextRenderMode::{Grayscale, SubpixelRgb}` setting in `TextEngine` / renderer config, rasterizing at 3x horizontal resolution (`sub_x` RGB channels) and blending via dual-source or per-channel coverage in WGSL when rendering on opaque backgrounds on non-HiDPI (`scale_factor <= 1.25`) desktop displays.

---

## 3. `GAP-REND-04`: Multi-Format Images & Async Network Image Loading

### Current Root Cause
`crates/craftui-render/src/texture.rs` only exposes `create_from_png` (using the `png` crate) and `create_from_rgba`.

### Target Architecture
1. **Multi-Format Decoding (`crates/craftui-render/Cargo.toml` & `texture.rs`):**
   - Add feature-gated `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp", "gif"] }` (`MIT OR Apache-2.0`, passes `deny.toml`) behind `image-formats` (enabled by default on `desktop`/`android`/`ios`, opt-in on lean `web`).
   - Add `TextureRegistry::create_from_bytes(&mut self, bytes: &[u8]) -> Result<TextureHandle>` with format sniffing (`image::guess_format`), EXIF orientation auto-rotation, and animated GIF/WebP frame sequence support (`AnimatedImageHandle`).
2. **Async Network Image Loader & LRU Cache (`crates/craftui-widgets/src/image_loader.rs`):**
   - Support `Image { src: "https://..." | "asset://..." | "file://..." }` alongside `texture: Option<TextureId>`.
   - Maintain a bounded LRU `ImageCache` (in-memory decoded textures + optional disk cache) keyed by URI, transitioning `ResourceState<TextureHandle>` (`Loading` placeholder -> `Ready` fade-in -> `Error` fallback) via `UiDispatcher`.

---

## 4. `GAP-REND-05`: GPU Path Tessellation & Complete SVG Engine

### Current Root Cause
- `gpu_sdf_backend.rs` handles `FillPath` and `StrokePath` via CPU `rasterize_bez_path` into atlas tiles, which stalls CPU when animating complex `Canvas` curves and clips at 8192px limits.
- `crates/craftui-render/src/svg.rs` is a minimal string scanner lacking `<g transform="...">`, `<defs>`, `<use>`, `<linearGradient>`, `<radialGradient>`, `<clipPath>`, and `style="..."` inheritance.

### Target Architecture
1. **GPU Path Tessellation (`lyon_tessellation`, `MIT OR Apache-2.0`):**
   - Add optional `lyon` tessellator in `gpu_sdf_backend.rs` caching vertex/index buffers (`PathMeshCache`) keyed by `u64` path hash + stroke width, rendered in a dedicated instanced/indexed `FillRule::NonZero`/`EvenOdd` WGSL triangle pass with `Transform2D` uniform transforms (eliminating CPU re-rasterization on scale/rotation/pan).
2. **Full SVG 1.1/2 Subset (`svg.rs`):**
   - Either integrate `usvg` (`MPL-2.0` — **NOT** allowed by `deny.toml`, DO NOT USE!) or expand `crates/craftui-render/src/svg.rs` using `roxmltree` (`MIT OR Apache-2.0`) + `kurbo` (`Apache-2.0 OR MIT`) to support:
     - Recursive `<g>` / `<svg>` group stack with `transform="translate(...) rotate(...) scale(...) matrix(...)"`
     - `<defs>`, `<use href="#id">`, `<linearGradient>`, `<radialGradient>`, `opacity`/`fill-opacity`/`stroke-opacity`, `stroke-linecap`/`linejoin`, and `<clipPath>`
     - Inline `style="fill:...;stroke:..."` CSS attribute parsing.

---

## 5. `GAP-REND-06`: Web Font Strategy, `RichText` Truncation & WASM Footprint

1. **Lazy Web Font Loader (`crates/craftui-platform-web/src/fonts.rs`):**
   - Add `WebFontLoader` that detects missing glyphs/scripts (Devanagari, Arabic, CJK, Emoji) during shaping or via explicit `register_web_font_url(url)` and fetches `.woff2`/`.ttf` asynchronously via `fetch()`, registering bytes into `TextEngine::register_fallback_font_bytes` and triggering `scheduler.request_frame()`.
2. **`RichText` `max_lines` & Ellipsis (`crates/craftui-text/src/engine.rs`):**
   - Enforce `max_lines` and `"…"` truncation in `build_rich_layout` (preserving per-span colors/weights up to the truncation boundary).
3. **WASM Size Budget (< 900 KB gzipped):**
   - Audit `wgpu` backend features on `wasm32` (allow `web-webgl-only` vs `web-webgpu`), strip unused `parley`/icu data tables where possible, and enforce a CI size budget check in `scripts/size_report.sh`.

---

## 6. `GAP-UI-01` .. `GAP-UI-04`: Text Selection, 2D/Draggable Scroll, Variable `VirtualList` & Incremental Web ARIA

### 1. Selectable `Text` & `RichText` (`GAP-UI-01`)
- Add `selectable: bool` property to `WidgetKind::Text` and `WidgetKind::RichText` (plus `.cui` schema `selectable: bool;`).
- Reuse `parley::editing::Selection` hit-testing (`Cursor::from_point`) inside `WidgetTree::handle_pointer` / `handle_key`:
  - Pointer drag selects character range; double-click selects word; triple-click selects line/paragraph.
  - Paint selection highlight rects behind glyph runs (`theme.primary.with_alpha(0.28)`).
  - Handle `Cmd/Ctrl+C` and `Cmd/Ctrl+A` when a selectable text node has focus.

### 2. 2D & Draggable `ScrollView` (`GAP-UI-02`)
- Upgrade `WidgetKind::ScrollView` from `axis: Axis, offset: f32` to `axes: ScrollAxes { vertical: bool, horizontal: bool }, offset: Point, velocity: Point, content_size: Size` (keeping `Axis` builder helpers backwards-compatible).
- Add `ScrollbarState` hit-testing in `events.rs`:
  - Clicking/dragging the vertical or horizontal scrollbar thumb translates pointer delta proportionally into `offset`.
  - Clicking the track jumps by one viewport page; hovering widens the thumb from 4px to 8px smoothly via `AnimatedProperty`.

### 3. Variable-Height `VirtualList` (`GAP-UI-03`)
- Replace uniform `i * item_extent` math in `crates/craftui-widgets/src/tree/layout.rs` with a `FenwickTree` / prefix-sum height table (`heights: Vec<f32>`, `estimated_extent: f32`):
  - Before an item is realized, its extent defaults to `estimated_extent`.
  - Once realized and measured by Taffy, update its slot in `O(log N)` (`fenwick.update(idx, measured - old)`) and adjust `scroll_offset` seamlessly if an item above the viewport changes size (preventing scroll jump).

### 4. Incremental Keyed Web ARIA Mirror (`GAP-UI-04`)
- Refactor `sync_dom_a11y_tree` in `crates/craftui-platform-web/src/runner.rs`:
  - Store `dom_nodes: HashMap<u64, Element>` instead of calling `root_node.set_text_content(None)`.
  - Diff old vs new `Vec<WebAriaNode>`: create elements only for newly added IDs, patch changed attributes (`aria-valuenow`, `aria-checked`, `aria-label`, `style`), reorder DOM children only when structure changes, and remove deleted IDs.
  - Attach delegated `focusin` and `keydown` listeners alongside `click` so screen-reader navigation synchronizes `WidgetTree::focused` and slider/checkbox actions without losing AT focus.

---

## 7. Verification Checklist (Tracks C & D)
- [ ] `cargo deny check licenses` passes cleanly (zero MPL/LGPL/GPL crates).
- [ ] Headless `gpu-sdf` & `TinySkia` golden PNG tests verify color emoji (`COLR`/bitmap) rendering, JPEG/WebP decoding, and `lyon` GPU-tessellated `FillPath`/`StrokePath`.
- [ ] `VirtualList` unit test with 10,000 variable-height items verifies `O(log N)` viewport range accuracy and zero scroll-offset drift.
- [ ] `ScrollView` drag test verifies thumb dragging and 2D scroll clamping.
- [ ] Web headless Chrome test verifies `#craftui-a11y-root` preserves DOM element identity (`===`) across `TextInput` typing updates.
