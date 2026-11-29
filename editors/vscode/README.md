# CraftUI for Visual Studio Code

Official Visual Studio Code language extension for [CraftUI](https://github.com/krinry/Craftui) declarative UI applications (`.cui`), published on crates.io at `craftui = "0.1.0"`.

## Features

- **Syntax Highlighting**: Full TextMate grammar for `.cui` templates, properties, two-way bindings (`<=>`), handler closures (`=>`), design presets (`Material3`, `Cupertino`, `WinUi`), and types.
- **Language Server Integration (`craftui-lsp`)**:
  - Live syntax & semantic diagnostics with fast sub-100ms feedback
  - Hover documentation for all 40+ built-in widgets (including `SafeArea`, `SegmentedControl`, `Accordion`, `DataTable`, `Spinner`, `Badge`, `SplitPane`, `ToastHost`, `Card`, `ListTile`, `Chip`, `AppBar`, `Drawer`, `DatePicker`, `TimePicker`, `TreeView`, `ReorderableList`, `MenuBar`, `Draggable`, `DropTarget`, `MediaPlayer`, `RichTextEditor`, `CustomShader`)
  - Intelligent auto-completion for widgets, properties, theme tokens (`Theme.background`, `Theme.primary`), and event closures
  - Hex color pickers and document color decorators (`#RRGGBBAA`)
- **Direct CLI Commands**:
  - `CraftUI: Scaffold New Project` (`craftui new <name> --template <template>`)
  - `CraftUI: Open Live Preview Window` (`craftui preview <file>`)
  - `CraftUI: Validate Current .cui File` (`craftui check <file>`)
  - `CraftUI: Audit Permissions (craftui.toml)` (`craftui permissions check craftui.toml`)
  - `CraftUI: Launch MCP Stdio Server` (`craftui mcp --stdio`)
  - `CraftUI: Run Toolchain Doctor` (`craftui doctor`)
  - `CraftUI: Restart Language Server`
- **Rich Snippets**:
  - `comp` (scaffold exported component)
  - `card` (adaptive Card container)
  - `tile` (ListTile row)
  - `appbar` (AppBar header)
  - `drawer` (Navigation Drawer panel)
  - `datepicker` (Calendar DatePicker)
  - `timepicker` (Clock TimePicker)
  - `reorder` (ReorderableList)
  - `media` (Hardware MediaPlayer)
  - `rich` (RichTextEditor)
  - `shader` (Custom WGSL shader surface)
  - `bottomnav` (Bottom navigation bar)

## Installation

### From crates.io
Install the toolchain binaries directly with Cargo:
```sh
cargo install craftui-cli craftui-lsp
```

### Installing the Extension
Download the VSIX for your operating system and architecture from the project's
release build artifacts, then run `code --install-extension <file>.vsix` or
use **Extensions: Install from VSIX** in VS Code. Platform-specific packages
built by CI include `craftui-lsp` and `craftui`; no local Rust toolchain is needed. Explicit `craftui.lspPath` and `craftui.cliPath` settings override bundled binaries.

For local extension development, symlink or copy `editors/vscode` to your VS Code extensions folder:
```sh
ln -s "$(pwd)/editors/vscode" ~/.vscode/extensions/craftui
```

Build `craftui` and `craftui-lsp`:
```sh
cargo build --release -p craftui-cli -p craftui-lsp
```
Unbundled development installs discover `craftui-lsp` and `craftui` binaries in your workspace `target/debug/` or `target/release/` directories or system `PATH`.
