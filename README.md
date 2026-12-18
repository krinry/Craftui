# CraftUI — Cross-Platform Declarative Rust GUI Framework

[![CI](https://github.com/krinry/Craftui/actions/workflows/ci.yml/badge.svg)](https://github.com/krinry/Craftui/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust 1.89+](https://img.shields.io/badge/rust-1.89%2B-orange.svg)](https://www.rust-lang.org)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows%20%7C%20Android%20%7C%20iOS%20%7C%20WASM-brightgreen.svg)](#status)
[![Version 0.1.0](https://img.shields.io/badge/version-0.1.0-informational.svg)](CHANGELOG.md)

**CraftUI** is an open-source, MIT-licensed **cross-platform declarative UI framework written in Rust**. Build native-feeling user interfaces for **Desktop (Linux, macOS, Windows), Android, iOS, and WebAssembly (WebGPU / WebGL2)** from a single Rust + `.cui` codebase—powered by a custom **instanced WGSL SDF GPU renderer (`wgpu`)**, **Taffy Flexbox & CSS Grid layout**, **Parley text shaping**, and **fine-grained reactive signals**.

You author screens in declarative `.cui` files compiled ahead-of-time (AOT) to type-safe Rust via `build.rs` (or hot-reloaded live during development), and keep application logic in standard Rust.

```cui
export component Counter {
    in-out property <int> count: 0;

    Column {
        gap: 12;
        padding: 24;

        Text { text: "Count: " + count; font_size: 24; }
        Button { text: "Add one"; on_tap => { count += 1; } }
    }
}
```

> **Status: early (`0.1.0`).** Read the [CI status table](#status) and the [Parity & Roadmap](docs/src/roadmap/parity-and-roadmap.md) (plus the [Gap Audit & Remediation Plan](docs/src/roadmap/gap-audit-and-remediation-plan.md)) before choosing CraftUI for production.

---

## Why CraftUI?

- **True Single-Codebase Rust UI (No WebView Runtime Overhead):** Unlike Electron or pure WebView wrappers, CraftUI renders directly on `wgpu` (Vulkan, Metal, DirectX 12, WebGPU, WebGL2) with optional `vello` and CPU software fallbacks (`vello_cpu`, `tiny-skia`).
- **Declarative `.cui` DSL + AOT Rust Codegen:** Expressive UI markup with typed properties, two-way bindings (`<=>`), `if` / keyed `for`, Material 3 / Cupertino / WinUI adaptive tokens, spring physics (`SpringSimulation`), and `animate` transitions—compiled at build time with zero runtime DSL parser overhead in release builds.
- **Fine-Grained Signal Reactivity (`no tree diffing`):** `Signal`, `Computed`, `Effect`, and scoped disposal update only the widgets and layout nodes that read a changed value.
- **Demand-Driven Event Loops:** Desktop, Android, and Web sleep when idle and wake on input, timers, or caret blinks.
- **Built-in Mobile & Desktop Tooling:** One `craftui.toml` manifest generates Android `AndroidManifest.xml` / Gradle projects and iOS templates across 35 standardized permissions, alongside `craftui-lsp`, a VS Code extension, and a built-in **MCP server (`craftui mcp --stdio`)** for AI coding assistants.

---

## Try the example app

[`examples/notes`](examples/notes) is a notes app with search, pinning, an editor, and saved data across desktop, Android, and WebAssembly:

```bash
# Desktop (Linux / macOS / Windows)
cargo run -p craftui-example-notes --features desktop

# Web (WebAssembly): writes dist/notes-web, then serve that folder
cargo run -p craftui-cli -- build --platform web --release -p craftui-example-notes -o dist/notes-web

# Android: writes a Gradle project, then builds the APK
cargo run -p craftui-cli -- build --platform android --release -p craftui-example-notes -o dist/notes-android
gradle -p dist/notes-android assembleDebug
```

Requirements and details are in [`examples/notes/README.md`](examples/notes/README.md).

### Included Examples

| Example | Focus | Directory |
| :--- | :--- | :--- |
| **Notes** | Search, pinning, persistence across Desktop, Web WASM & Android | [`examples/notes`](examples/notes) |
| **ScanCraft** | Document scanner UI, image filters, `SafeArea`, `DataTable` | [`examples/scancraft`](examples/scancraft) |
| **Showcase** | Material 3 / Cupertino / WinUI presets, glassmorphism, springs | [`examples/showcase`](examples/showcase) |
| **Craftpad** | Experimental browser `.cui` editor + live WASM canvas | [`examples/craftpad`](examples/craftpad) |
| **Whiteboard** | Interactive drawing & `Canvas` vector gestures | [`examples/whiteboard`](examples/whiteboard) |
| **Todo CRUD / Settings / Counter** | State management, forms, two-way bindings, quickstarts | [`examples/todo_crud`](examples/todo_crud), [`examples/settings_form`](examples/settings_form), [`examples/counter`](examples/counter) |

---

## Status

What the project's CI checks on every change, and what it does not.

| Area | Checked automatically | Not checked |
|---|---|---|
| Framework (Linux) | Formatting, clippy with warnings denied, the whole test suite (including headless GPU-SDF WGSL shader & screenshot tests). UI tests run without a window. | Interactive desktop windows & tray popups. |
| Web | The notes and Craftpad apps are built to WebAssembly and driven in headless Chrome: start, paint, edit, save, and reload. | Real mobile browsers; WebGPU driver variance. |
| Android | The notes app is built into a debug APK (`craftui build --platform android`), package contents verified, plus an ARM64 emulator boot smoke job in CI. | Release Play Store signing; physical-device hardware camera/media UI. |
| macOS, Windows | Clippy with warnings denied and the whole test suite on every pull request and push. | Interactive windows, hardware media playback. |
| iOS | `craftui-platform-ios` compiles for `aarch64-apple-ios-sim` and generated Swift templates (`AVFoundation`, UIKit, `MethodChannel`) are typechecked with `swiftc` in macOS CI. | Linking and running an `.ipa` bundle on a physical iPhone or interactive Simulator UI. |

Known gaps (see the full [Gap Audit & Remediation Plan](docs/src/roadmap/gap-audit-and-remediation-plan.md)):

- `crates.io` initial `0.1.0` publishing is scripted in [`scripts/publish-crates.sh`](scripts/publish-crates.sh) and verified via `--package-check` / dry-run, awaiting maintainer `CARGO_REGISTRY_TOKEN`.
- Editing `.cui` files while the app runs uses an interpreter (`craftui-runtime`) separate from the build-time compiler (`craftui-dsl`); all built-in widgets and Material 3 variants are aligned, though subtle expression edge cases can still differ.
- Native media playback dispatches `dev.craftui.media` (`android.media.MediaPlayer` on Android, `AVPlayer` on iOS); desktop playback state tracks elapsed duration without bundling a heavy audio/video decoder crate.
- The lean WebAssembly file for the notes app is about 4.1 MB before compression (~1.21 MB gzipped).

---

## What is in the box

- **The `.cui` language**: components, typed properties, callbacks, two-way bindings (`<=>`), `if` / keyed `for`, imports, theme tokens, `animate` blocks. Errors are reported at build time with file and line.
- **Reactive state**: signals, computed values, and effects (`craftui-reactive`). Only the parts of the interface that read a changed value are updated.
- **47+ Built-in Widgets**: layout (`Row`, `Column`, `Stack`, `Grid`, `ScrollView`, `SafeArea`, `SplitPane`), text and input (`Text`, `RichText`, `TextInput`, `TextArea`, `RichTextEditor`, `Checkbox`, `Switch`, `Slider`, `Select`, `DatePicker`, `TimePicker`), lists (`VirtualList`, `VirtualGrid`, `DataTable`, `TreeView`, `ReorderableList`), navigation & overlays (`AppBar`, `Drawer`, `Tabs`, `BottomNavBar`, `SegmentedControl`, `MenuBar`, `Modal`, `BottomSheet`, `ToastHost`), `Canvas`, `CustomShader`, and Material-style components.
- **Hybrid GPU & CPU Rendering**: pure-WGSL instanced SDF shader (`gpu-sdf`) with Kawase backdrop blur, optional `vello` GPU compute (`gpu-vello`), and `vello_cpu` / `tiny-skia` software fallbacks.
- **Themes & Adaptive Presets**: light, dark, AMOLED, high-contrast token sets, plus `Material3`, `Cupertino`, and `WinUi` presets and RTL layout mirroring.
- **Animations & Physics**: Closed-form analytical damped harmonic oscillator springs (`SpringSimulation`, `SpringConfig::bouncy`, `snappy`, `smooth`), velocity preservation, and zero numerical drift.
- **Text & Typography**: Multilingual script shaping via `parley`, inline text editor, `RichText` with multi-style `TextSpan` support, and bundled 65 KB `Vera.ttf` fallback font.
- **AI & MCP Protocol**: Native Model Context Protocol server (`craftui mcp --stdio`) providing AI assistants with live `.cui` validation, widget catalog introspection, component scaffolding, and headless PNG rendering.
- **Tools**: the `craftui` CLI (`new`, `run`, `build`, `check`, `preview`, `doctor`, `permissions`, `mcp`), a language server (`craftui-lsp`), and a VS Code extension in [`editors/vscode`](editors/vscode) with syntax highlighting and IntelliSense snippets.

---

## Start a project

```bash
# Install the CraftUI CLI from crates.io (once published) or from source:
cargo install craftui-cli craftui-lsp

# Create a new app:
craftui new my_app
cd my_app
```

Or install from source if developing the framework:

```bash
git clone https://github.com/krinry/Craftui
cd Craftui
cargo install --path tools/craftui-cli --path tools/craftui-lsp
cd ..
craftui new my_app
cd my_app
```

Then run development tools:

```bash
craftui check ui/main.cui     # validate the interface file
craftui run --platform desktop
```

---

## Workspace Crates

| Crate | Purpose |
| :--- | :--- |
| [`craftui`](crates/craftui) | Unified user-facing facade & feature flags (`desktop`, `android`, `ios`, `web`, `web-lean`) |
| [`craftui-core`](crates/craftui-core) | Geometry, colors, styles, events, themes, permissions, i18n, plugin `MethodChannel` |
| [`craftui-reactive`](crates/craftui-reactive) | Generational `SlotMap` signals, `Computed`, `Effect`, `Scope`, timers |
| [`craftui-layout`](crates/craftui-layout) | Dirty-tracked `taffy` Flexbox & CSS Grid bridge, `SafeArea`, RTL |
| [`craftui-text`](crates/craftui-text) | `parley` + `fontique` shaping, LRU layout cache, `TextEditorState` |
| [`craftui-render`](crates/craftui-render) | `PaintScene`, `gpu-sdf` WGSL renderer, `gpu-vello`, `vello_cpu`, `tiny-skia` |
| [`craftui-a11y`](crates/craftui-a11y) | Incremental `accesskit` semantic tree synchronization |
| [`craftui-widgets`](crates/craftui-widgets) | Retained `WidgetTree`, 47 widget kinds, `GestureArena`, `Router`, animations |
| [`craftui-dsl`](crates/craftui-dsl) | `.cui` lexer (`logos`), lossless CST (`rowan`), validator, AOT Rust codegen |
| [`craftui-runtime`](crates/craftui-runtime) | Dev-mode hot-reload `.cui` interpreter |
| [`craftui-macros`](crates/craftui-macros) | `cui!` inline Rust proc-macro & `#[component]` |
| [`craftui-platform-*`](crates/craftui-platform-desktop) | Platform shells for Desktop, Android, iOS, and WebAssembly |
| [`craftui-cli`](tools/craftui-cli) / [`craftui-lsp`](tools/craftui-lsp) | CLI bundler/MCP server and `.cui` Language Server |

---

## Documentation

The book is in [`docs/`](docs/src/SUMMARY.md):

- [Installation](docs/src/getting-started/installation-linux-android.md)
- [Quickstart](docs/src/getting-started/quickstart.md)
- [The `.cui` language](docs/src/dsl/syntax-guide.md)
- [Cheatsheet & Quick Reference](docs/src/dsl/cheatsheet.md)
- [Reactivity and Rust](docs/src/dsl/reactivity.md)
- [Widget catalog](docs/src/widgets/catalog.md)
- [Building the notes app](docs/src/guides/notes-app.md)
- [UI Cookbook & Recipes](docs/src/guides/cookbook.md)
- [Developing with AI & MCP](docs/src/guides/ai-and-mcp.md)
- [Parity & Roadmap](docs/src/roadmap/parity-and-roadmap.md) & [Gap Audit & Remediation Plan](docs/src/roadmap/gap-audit-and-remediation-plan.md)
- Platform guides: [desktop](docs/src/platforms/linux-desktop.md), [Android](docs/src/platforms/android-on-linux.md), [Web](docs/src/platforms/web.md)

Every `cui` example in the documentation is compiled by the test suite, so the examples stay valid as the language changes.

Design notes and plans written before and during development are in [`docs/design/`](docs/design/README.md). They describe intent and are not always accurate about the current code; where they disagree with the book, the book is right.

---

## AI & MCP Support

CraftUI is designed so developers and AI agents can write and inspect code with confidence:

- **[`llms.txt`](llms.txt) & [`docs/llms-full.txt`](docs/llms-full.txt)**: Standardized LLM context specification for AI coding assistants.
- **`.cursorrules` & `.github/copilot-instructions.md`**: Zero-configuration prompt instructions enforcing `.cui` grammar and preventing HTML/JSX hallucinations.
- **Model Context Protocol (MCP)**: Connect AI coding agents directly to CraftUI tooling (`craftui check --json`, live preview, permissions audit). Read the [AI & MCP Guide](docs/src/guides/ai-and-mcp.md).
- **Autonomous Agent Skill**: Built-in skill in [`.agents/skills/craftui/SKILL.md`](.agents/skills/craftui/SKILL.md) for agentic engineering workflows.

---

## Developing CraftUI

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the layout of the repository and [`CHANGELOG.md`](CHANGELOG.md) for recent changes.

## License

[MIT](LICENSE). Dependencies under GPL, LGPL or AGPL are not accepted; CI enforces this with `cargo deny`.
