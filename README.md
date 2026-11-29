# CraftUI

A declarative UI framework written in Rust. One codebase draws its own
interface on desktop (Linux, macOS, Windows), Android, iOS and the Web. MIT licensed.

You describe the interface in `.cui` files, which are compiled to Rust when the
app is built, and keep the app's logic in ordinary Rust.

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

> **Status: early.** Version 0.1.0, not published on crates.io, and the API
> will change. Read the [status table](#status) and the
> [Parity & Roadmap](docs/src/roadmap/parity-and-roadmap.md) before choosing it
> for a project.

## Try the example app

`examples/notes` is a notes app with search, pinning, an editor and saved data.
It runs on all three platform families from the same code.

```bash
# Desktop
cargo run -p craftui-example-notes --features desktop

# Web: writes dist/notes-web, then serve that folder
cargo run -p craftui-cli -- build --platform web --release -p craftui-example-notes -o dist/notes-web

# Android: writes a Gradle project, then builds the APK
cargo run -p craftui-cli -- build --platform android --release -p craftui-example-notes -o dist/notes-android
gradle -p dist/notes-android assembleDebug
```

Requirements and details are in [`examples/notes/README.md`](examples/notes/README.md).

## Status

What the project's CI checks on every change, and what it does not.

| Area | Checked automatically | Not checked |
|---|---|---|
| Framework (Linux) | Formatting, clippy with warnings denied, the whole test suite (including headless GPU-SDF WGSL shader & screenshot tests). UI tests run without a window. | Interactive desktop windows & tray popups. |
| Web | The notes and Craftpad apps are built to WebAssembly and driven in headless Chrome: start, paint, edit, save, and reload. | Real mobile browsers; WebGPU driver variance. |
| Android | The notes app is built into a debug APK (`craftui build --platform android`), package contents verified, plus an ARM64 emulator boot smoke job in CI. | Release Play Store signing; physical-device hardware camera/media UI. |
| macOS, Windows | Clippy with warnings denied and the whole test suite on every pull request and push. | Interactive windows, hardware media playback. |
| iOS | `craftui-platform-ios` compiles for `aarch64-apple-ios-sim` and generated Swift templates (`AVFoundation`, UIKit, `MethodChannel`) are typechecked with `swiftc` in macOS CI. | Linking and running an `.ipa` bundle on a physical iPhone or interactive Simulator UI. |

Known gaps:

- `crates.io` initial `0.1.0` publishing is scripted in `scripts/publish-crates.sh` and verified via `--package-check` / dry-run, awaiting maintainer `CARGO_REGISTRY_TOKEN`.
- Editing `.cui` files while the app runs uses an interpreter (`craftui-runtime`)
  separate from the build-time compiler (`craftui-dsl`); all built-in widgets
  and Material 3 variants are aligned, though subtle expression edge cases can still differ.
- Native media playback dispatches `dev.craftui.media` (`android.media.MediaPlayer` on Android, `AVPlayer` on iOS); desktop playback state tracks elapsed duration without bundling a heavy audio/video decoder crate.
- The lean WebAssembly file for the notes app is about 4.1 MB before compression (~1.21 MB gzipped).

## What is in the box

- **The `.cui` language**: components, typed properties, callbacks, two-way
  bindings (`<=>`), `if` / `for`, imports, theme tokens, `animate` blocks.
  Errors are reported at build time with file and line.
- **Reactive state**: signals, computed values and effects. Only the parts of
  the interface that read a changed value are updated.
- **Widgets**: layout (`Row`, `Column`, `Stack`, `Grid`, `ScrollView`,
  `SafeArea`), text and input (`Text`, `TextInput`, `TextArea`, `Checkbox`,
  `Switch`, `Slider`, `Select`), lists (`VirtualList`, `VirtualGrid`,
  `DataTable`), overlays (`Modal`, `BottomSheet`, `ToastHost`), `Canvas`, and a
  Material-style component library written in `.cui`.
- **Rendering**: a GPU renderer on `wgpu`, an optional Vello renderer, and CPU
  renderers for machines without a GPU and for tests.
- **Themes**: light, dark, AMOLED and high-contrast token sets.
- **Platform services**: clipboard, file dialogs, permissions, haptics, sharing,
  secure storage. How complete each one is differs by platform.
- **Animations & Physics**: Closed-form analytical damped harmonic oscillator springs
  (`SpringSimulation`, `SpringConfig::bouncy`, `snappy`, `smooth`), velocity preservation,
  and zero numerical drift.
- **Text & Typography**: Multilingual script shaping, inline text editor, `RichText` with
  multi-style `TextSpan` support, and Unicode emoji detection.
- **Craftpad**: Experimental browser editor and WASM canvas (`examples/craftpad`); the desktop studio preview remains a mockup.
- **AI & MCP Protocol**: Native Model Context Protocol server (`craftui mcp --stdio`)
  providing AI assistants with live `.cui` validation, widget catalog introspection, component
  scaffolding, and headless PNG rendering.
- **Tools**: the `craftui` command (`new`, `run`, `build`, `check`, `preview`,
  `doctor`, `permissions`, `mcp`), a language server (`craftui-lsp`), and a VS Code extension
  in `editors/vscode` with syntax highlighting and IntelliSense snippets.

## Start a project

```bash
git clone https://github.com/krinry/Craftui
cd Craftui
cargo install --path tools/craftui-cli

# Create the app beside the clone, not inside it: a package inside `Craftui`
# would be caught by that workspace, which does not list it, and Cargo would
# reject the build.
cd ..
craftui new my_app
cd my_app
```

Because CraftUI is not on crates.io, open the new project's `Cargo.toml` and
point the `craftui` dependency at your clone:

```toml
craftui = { path = "../Craftui/crates/craftui" }
```

Then:

```bash
craftui check ui/main.cui     # validate the interface file
craftui run --platform desktop
```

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
- Platform guides: [desktop](docs/src/platforms/linux-desktop.md),
  [Android](docs/src/platforms/android-on-linux.md),
  [Web](docs/src/platforms/web.md)

Every `cui` example in the documentation is compiled by the test suite, so the
examples stay valid as the language changes.

Design notes and plans written before and during development are in
[`docs/design/`](docs/design/README.md). They describe intent and are not always
accurate about the current code; where they disagree with the book, the book is
right.

## AI & MCP Support

CraftUI is designed so developers and AI agents can write and inspect code with confidence:

- **[`llms.txt`](llms.txt) & [`docs/llms-full.txt`](docs/llms-full.txt)**: Standardized LLM context specification for Claude, ChatGPT, Gemini, and DeepSeek.
- **`.cursorrules` & `.github/copilot-instructions.md`**: Zero-configuration prompt instructions for Cursor, Windsurf, and Copilot that enforce `.cui` grammar and prevent web/JSX hallucinations.
- **Model Context Protocol (MCP)**: Connect AI coding agents directly to CraftUI tooling (`craftui check --json`, live preview, permissions audit). Read the [AI & MCP Guide](docs/src/guides/ai-and-mcp.md).
- **Autonomous Agent Skill**: Built-in skill in [`.agents/skills/craftui/SKILL.md`](.agents/skills/craftui/SKILL.md) for agentic engineering workflows.

## Developing CraftUI

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the layout of the repository and
[`CHANGELOG.md`](CHANGELOG.md) for recent changes.

## License

[MIT](LICENSE). Dependencies under GPL, LGPL or AGPL are not accepted; CI
enforces this with `cargo deny`.
