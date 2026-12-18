# craftui

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/krinry/Craftui/blob/main/LICENSE)
[![Repository](https://img.shields.io/badge/github-krinry%2FCraftui-black.svg)](https://github.com/krinry/Craftui)

**CraftUI** is a cross-platform declarative GUI framework written in Rust for **Desktop (Linux, macOS, Windows), Android, iOS, and WebAssembly**.

The `craftui` crate is the unified user-facing facade re-exporting all workspace subsystems and `craftui::prelude::*`.

```rust
use craftui::prelude::*;
```

## Modules

| Path | Crate | Contents |
|---|---|---|
| `craftui::core` | `craftui-core` | Geometry, colors, events, theme tokens, platform services, permissions. |
| `craftui::reactive` | `craftui-reactive` | `Signal`, `Computed`, effects, `Scope`. |
| `craftui::layout` | `craftui-layout` | `LayoutStyle` and Taffy Flexbox/CSS Grid engine. |
| `craftui::text` | `craftui-text` | Text shaping, measuring, and editing state via Parley. |
| `craftui::render` | `craftui-render` | `PaintScene` and GPU (`gpu-sdf`, `gpu-vello`) / CPU (`vello_cpu`, `tiny-skia`) renderers. |
| `craftui::widgets` | `craftui-widgets` | `WidgetTree`, 47+ built-in widgets, `GestureArena`, `Router`, animations. |
| `craftui::a11y` | `craftui-a11y` | Semantic accessibility tree via AccessKit. |
| `craftui::dsl` | `craftui-dsl` | The `.cui` compiler (`build.rs`). Feature `dsl`. |
| `craftui::runtime` | `craftui-runtime` | Run-time `.cui` interpreter for hot-reload. Feature `hot-reload`. |
| `craftui::platform_desktop`, `platform_android`, `platform_ios`, `platform_web` | `craftui-platform-*` | Platform runners, each behind its feature. |

## Features

| Feature | Default | Effect |
|---|---|---|
| `desktop` | yes | Desktop window runner (`run_app`). Turn off for Android and Web builds. |
| `android` | no | Android runner (`GameActivity`). |
| `ios` | no | iOS C-ABI & Metal runner. |
| `web` | no | WebAssembly runner (`wasm-bindgen`). |
| `web-lean` | no | Minimal WebAssembly feature set (`web`, `dsl`, `embedded-fallback-font`, `gpu-sdf`, `cpu-tiny-skia`). |
| `dsl` | yes | The `.cui` compiler, for use from `build.rs`. |
| `hot-reload` | yes | Reload `.cui` files while the app runs. Implies `dsl`. |
| `embedded-fallback-font` | yes | Bundles 65 KB `Vera.ttf` so text renders without system fonts. Needed on Web and headless tests. |
| `gpu-sdf` | yes | Default pure-WGSL instanced SDF GPU renderer. |
| `gpu-vello` | yes | Vello GPU compute renderer. |
| `cpu-vello` | yes | Vello CPU renderer, used as a fallback and for headless rendering. |
| `cpu-tiny-skia` | yes | tiny-skia CPU renderer. |

A package that targets all platforms usually disables defaults and re-enables what it needs, with `desktop` behind a feature of its own. [`examples/notes/Cargo.toml`](https://github.com/krinry/Craftui/blob/main/examples/notes/Cargo.toml) shows the arrangement.

## Starting an app

```rust
use craftui::prelude::*;

mod ui {
    include!(concat!(env!("OUT_DIR"), "/main.rs"));
}

fn main() -> craftui::core::Result<()> {
    run_app(WindowConfig::default(), |cx, tree, _ctx| {
        let view = ui::MainView::new(cx);
        view.build(cx, tree)
    })
}
```

See [The CraftUI Book](https://github.com/krinry/Craftui/tree/main/docs/src/SUMMARY.md) for the `.cui` language guide, widget catalog, and platform deployment guides.
