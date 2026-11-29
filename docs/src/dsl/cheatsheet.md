# CraftUI Cheatsheet

A quick reference for the `.cui` language, built-in widgets, layout styles, and Rust reactive primitives.

## Installation & Crates.io Setup

CraftUI v0.1.0 is published on [crates.io](https://crates.io/crates/craftui).

### Install Toolchain CLI & LSP
```bash
cargo install craftui-cli craftui-lsp
```

### Scaffold a New Project
```bash
# Available templates: counter, dashboard, mobile, plugin
craftui new my_app --template counter
cd my_app
craftui run --platform desktop
```

### `Cargo.toml`
```toml
[package]
name = "my_app"
version = "0.1.0"
edition = "2024"

[dependencies]
craftui = "0.1.0"

[build-dependencies]
craftui-dsl = "0.1.0"
```

### `build.rs`
```rust
fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=craftui.toml");
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    craftui_dsl::compile_cui_dir("ui", &out_dir).expect("failed compiling .cui templates");
}
```

---

## Component Skeleton

```cui
export component CheatsheetDemo {
    in-out property <int> counter: 0;
    in-out property <string> username: "";
    in-out property <bool> is_active: true;

    callback on_submit(string);

    Column {
        width: 100%;
        height: 100%;
        padding: 16dp;
        gap: 12dp;
        background: Theme.background;

        Text {
            text: "Hello, " + username;
            font_size: 20;
            color: Theme.text_primary;
        }

        TextInput {
            placeholder: "Enter name...";
            value <=> username;
        }

        Button {
            text: "Submit";
            background: Theme.primary;
            foreground: Theme.on_primary;
            on_tap => { on_submit(username); }
        }
    }
}
```

---

## Types & Properties

```text
in-out property <int> count: 0;           // 64-bit integer
in-out property <float> ratio: 0.5;       // 64-bit float
in-out property <string> text: "Hello";   // UTF-8 string
in-out property <bool> enabled: true;     // Boolean
in-out property <color> bg: #1E293B;      // Hex color
in-out property <length> pad: 16dp;       // Length (dp, px, %)
in-out property <[string]> tags: [];      // Array / List
callback on_action(string, int);          // Event callback to Rust
```

---

## Common Layout Properties

```text
width: 100%;            // or 250dp, auto
height: 100%;           // or 48dp, auto
min_width: 0dp;         // allow flex child to shrink below content
max_width: 720dp;       // upper constraint
padding: 16dp;          // all sides
padding_x: 12dp;        // left & right
padding_y: 8dp;         // top & bottom
margin: 8dp;            // outer spacing
gap: 12dp;              // spacing between children in Row/Column
flex_grow: 1.0;         // share available space
flex_shrink: 1.0;       // shrink when overflowing
flex_basis: 0dp;        // starting size on main axis
align: Center;          // Start | Center | End | Stretch
justify: SpaceBetween;  // Start | Center | End | SpaceBetween | SpaceAround
background: Theme.surface;
border_radius: 8dp;
border_color: Theme.border;
border_width: 1dp;
opacity: 0.95;
visible: is_active;
```

---

## Control Flow

### If / Else
```text
if is_logged_in : Column {
    Text { text: "Welcome back!"; }
} else : Button {
    text: "Log in";
    on_tap => { on_login(); }
}
```

### For Loops
```text
for item in item_list : Row {
    gap: 8dp;
    Text { text: item.name; flex_grow: 1.0; }
    Button { text: "Remove"; on_tap => { on_remove(item.id); } }
}
```

---

## Complete Widgets Summary

| Widget | Purpose | Key Properties / Events |
|---|---|---|
| `Column` | Vertical flexbox | `gap`, `align`, `justify`, `padding`, `width`, `height` |
| `Row` | Horizontal flexbox | `gap`, `align`, `justify`, `padding`, `width`, `height` |
| `Stack` | Layered Z-order overlays | `top`, `bottom`, `left`, `right`, `clip` |
| `Grid` | Structured column grid | `columns: 3;`, `gap`, `align`, `justify` |
| `ScrollView` | Kinetic scroll container | `direction: Vertical;` or `Horizontal;` |
| `SafeArea` | Inset away from notches & status bars | `padding`, `width`, `height` |
| `SplitPane` | Resizable sash divider | `direction`, `ratio <=> split;`, `min_first`, `min_second` |
| `Spacer` | Expands to push siblings | `flex_grow: 1.0;` |
| `Divider` | Separation line | `direction`, `thickness`, `color` |
| `Text` | Shaped typography label | `text`, `font_size`, `font_weight`, `color`, `max_lines` |
| `Button` | Interactive tap button (adaptive) | `text`, `background`, `foreground`, `on_tap => {}` |
| `TextInput` | Single-line text input | `value <=> text;`, `placeholder`, `on_change`, `on_submit` |
| `TextArea` | Multi-line text area | `value <=> body;`, `placeholder`, `flex_grow: 1.0;` |
| `Checkbox` | Toggle checkbox | `checked <=> is_checked;`, `label`, `on_change` |
| `Switch` | Animated toggle switch | `checked <=> is_on;`, `label`, `on_change` |
| `Slider` | Continuous numeric range | `value <=> val;`, `min`, `max`, `step`, `on_change` |
| `Icon` | Vector SVG / system icon | `svg: "name";`, `size: 24;`, `color` |
| `Image` | GPU texture / asset image | `source: "path.png";`, `fit: Cover;`, `border_radius` |
| `Canvas` | Direct vector drawing surface | `on_paint => {}`, `on_pointer => {}` |
| `Card` | M3/adaptive card surface | `variant: Elevated;` (or `Filled`, `Outlined`), `background` |
| `ListTile` | Standard row with leading/trailing | `title`, `subtitle`, `leading`, `trailing`, `on_tap => {}` |
| `Chip` | Filter/action chip | `label`, `icon`, `selected <=> is_sel;`, `on_tap => {}` |
| `AppBar` | Top header bar | `title`, `leading_icon`, `elevation`, `on_tap => {}` |
| `Drawer` | Slide-out navigation drawer | `open <=> is_open;`, `width: 280;`, `on_close => {}` |
| `Tabs` | Tab navigation switcher | `tabs`, `active <=> tab_idx;`, `on_change => {}` |
| `SegmentedControl` | Segmented sliding toggle | `items`, `selected <=> idx;`, `on_change => {}` |
| `BottomNavBar` | Mobile navigation bar | `items`, `icons`, `selected <=> idx;`, `on_change => {}` |
| `FloatingActionButton` | High-emphasis FAB | `icon`, `label`, `foreground`, `background`, `on_tap => {}` |
| `Accordion` | Collapsible disclosure card | `title`, `expanded <=> is_open;`, `on_toggle => {}` |
| `DataTable` | Multi-column sorted data table | `columns`, `rows`, `selected <=> row_idx;`, `striped: true;` |
| `DatePicker` | Calendar date picker | `value <=> date_str;` (`YYYY-MM-DD`), `on_change => {}` |
| `TimePicker` | Clock time picker | `value <=> time_str;` (`HH:MM`), `use_24h`, `on_change => {}` |
| `TreeView` | Collapsible item hierarchy | `items: ["A/1", "A/2"]`, `selected <=> idx;`, `row_height` |
| `ReorderableList` | Drag-to-reorder list | `items <=> item_list;`, `selected <=> idx;`, `on_reorder => {}` |
| `MenuBar` | Top horizontal menu bar | `menus: ["File:New,Open,Exit"]`, `on_select => {}` |
| `Draggable` | Drag source | `payload: "item_id";` |
| `DropTarget` | Drop zone | `accept_prefix: "item";`, `on_drop => {}` |
| `MediaPlayer` | Native audio/video player | `source`, `autoplay`, `show_controls`, `on_toggle_play => {}` |
| `RichTextEditor` | Formatted rich text editor | `value <=> content;`, `placeholder`, `on_change => {}` |
| `CustomShader` | Hardware WGSL fragment shader | `shader_id: 1;`, `width: 100%;`, `height: 300;` |
| `VirtualList` | 10k+ recycling list | `item_count: count;`, `item_extent: 56;` |
| `Spinner` | Circular loading indicator | `size: 24;`, `thickness: 3;`, `color: Theme.primary;` |
| `ProgressIndicator` | Linear progress bar | `progress: 0.75;`, `color: Theme.primary;` |
| `Badge` | Status indicator pill | `label: "New";`, `background: Theme.primary;` |
| `ToastHost` | Ephemeral toast overlay | `items: [ToastItem]`, `on_dismiss => {}` |
| `Modal` | Dialog overlay | `open <=> is_open;`, `title: "Confirm";`, `on_close => {}` |
| `BottomSheet` | Mobile bottom sheet | `open <=> is_open;`, `on_close => {}` |
| `PlatformView` | Native OS view hole-punch | `view_id: 1;` |
| `HtmlView` | Embedded webview with IPC | `src: "https://...";`, `html: "<h1>Hi</h1>";` |

---

## Theme Tokens

| Token | Semantic Role |
|---|---|
| `Theme.background` | Main window background |
| `Theme.surface` | Cards, popups, and elevated panels |
| `Theme.surface_variant` | Input fields, chips, secondary surfaces |
| `Theme.primary` | Accent & active highlight brand color |
| `Theme.on_primary` | Text/icons drawn on `Theme.primary` |
| `Theme.text_primary` | High-contrast body & header text |
| `Theme.text_secondary` | Muted subtitles, labels, and placeholders |
| `Theme.border` | Dividers and element outlines |
| `Theme.danger` | Destructive actions and error messages |
| `Theme.on_error` | Text/icons drawn on `Theme.danger` |

---

## Rust Reactivity & Controllers

```rust
use craftui::prelude::*;

// 1. Create root scope
let cx = Scope::root();

// 2. Reactive signals
let count = cx.signal(0);
let title = cx.signal(String::from("Notes"));

count.get();                // read (tracks dependency)
count.get_untracked();      // read without tracking
count.set(10);              // write & notify
count.update(|n| *n += 1);  // mutate in-place

// 3. Computed value
let is_positive = cx.computed(move || count.get() > 0);

// 4. Effect (runs when read signals change)
cx.effect(move || {
    println!("Count updated to: {}", count.get());
});

// 5. Mount generated UI screen
let screen = MainViewScreen::new(cx);
screen.count.bind(count);
```

---

## Advanced Capabilities

### Custom WGSL Shaders
```rust
let mut reg = ShaderRegistry::global().write().unwrap();
let shader_id = reg.register("aurora", WGSL_SOURCE, UNIFORMS_SIZE);
```

### Desktop System Tray & Global Shortcuts
```rust
let tray = DesktopSystemTrayBackend::new()?;
tray.set_tooltip("CraftUI Background Agent");
tray.register_global_shortcut(GlobalShortcut::new("Ctrl+Shift+Space"), move || {
    println!("Global shortcut fired!");
});
```

### Internationalization & RTL
```rust
tree.set_locale("ar-EG");
tree.set_direction(TextDirection::Rtl);
```
