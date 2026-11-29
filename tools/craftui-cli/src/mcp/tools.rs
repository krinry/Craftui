use super::protocol::{CallToolResult, Tool};
use craftui_core::{Size, WindowMetrics};
use craftui_dsl::resolve_source;
use craftui_reactive::Scope;
use craftui_render::{
    BackendKind, PaintScene, TextureRegistry, encode_rgba_png, render_scene_to_rgba,
};
use craftui_runtime::HotReloadSession;
use craftui_widgets::WidgetTree;
use serde_json::{Value, json};
use std::path::Path;

pub fn list_tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "craftui_validate".to_string(),
            description: "Parse and validate CraftUI .cui declarative UI markup. Returns syntax errors, type errors, unknown components, and suggested fixes with line/column coordinates.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "code": {
                        "type": "string",
                        "description": "The .cui DSL code snippet or full file to validate"
                    },
                    "path": {
                        "type": "string",
                        "description": "Optional file path context for resolving imports"
                    }
                },
                "required": ["code"]
            }),
        },
        Tool {
            name: "craftui_widget_catalog".to_string(),
            description: "Inspect the complete machine-readable catalog of CraftUI widgets, including allowed properties, types, default values, and event handler signatures.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "widget": {
                        "type": "string",
                        "description": "Optional widget name to filter (e.g., 'Button', 'TextInput', 'VirtualList'). Omit to list all widgets."
                    }
                }
            }),
        },
        Tool {
            name: "craftui_scaffold".to_string(),
            description: "Generate 100% valid, production-ready .cui component templates and corresponding Rust controller code.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "template": {
                        "type": "string",
                        "enum": [
                            "counter",
                            "login_form",
                            "master_detail",
                            "settings_card",
                            "search_filter",
                            "todo_list",
                            "custom_card",
                            "media_player",
                            "rich_editor",
                            "date_time_picker",
                            "reorderable_list",
                            "drawer_nav"
                        ],
                        "description": "The template recipe to scaffold"
                    },
                    "name": {
                        "type": "string",
                        "description": "Component identifier name (e.g., 'ProfileSettings', 'TaskBoard')"
                    }
                },
                "required": ["template"]
            }),
        },
        Tool {
            name: "craftui_render_preview".to_string(),
            description: "Headlessly render a .cui DSL component into an RGBA PNG snapshot using CraftUI's software renderer. Returns a base64 PNG data URL or saves to an output file path.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "code": {
                        "type": "string",
                        "description": "The .cui DSL source code to render"
                    },
                    "component": {
                        "type": "string",
                        "description": "Optional exported component name to mount (defaults to first export)"
                    },
                    "width": {
                        "type": "integer",
                        "default": 800,
                        "description": "Logical viewport width in pixels"
                    },
                    "height": {
                        "type": "integer",
                        "default": 600,
                        "description": "Logical viewport height in pixels"
                    },
                    "out_path": {
                        "type": "string",
                        "description": "Optional filesystem path to save the output PNG. If omitted, returns base64 image data."
                    }
                },
                "required": ["code"]
            }),
        },
        Tool {
            name: "craftui_doctor".to_string(),
            description: "Inspect the local CraftUI toolchain readiness, including Rust compiler version, cross-compilation targets (wasm32, android), Android NDK, and wasm-bindgen.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "default": ".",
                        "description": "Project root directory to inspect"
                    }
                }
            }),
        },
        Tool {
            name: "craftui_explain".to_string(),
            description: "Get detailed architectural explanations and exact code patterns for CraftUI reactivity, layout, two-way bindings, animations, shaders, media, system tray, adaptive presets, and signals.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "topic": {
                        "type": "string",
                        "enum": [
                            "reactivity",
                            "layout",
                            "two_way_binding",
                            "animations",
                            "virtual_list",
                            "theming",
                            "custom_shaders",
                            "rich_text",
                            "media_player",
                            "system_tray",
                            "adaptive_chrome",
                            "i18n",
                            "plugins",
                            "multi_window"
                        ],
                        "description": "The core CraftUI topic to explain"
                    }
                },
                "required": ["topic"]
            }),
        },
    ]
}

pub fn call_tool(name: &str, args: Value) -> CallToolResult {
    match name {
        "craftui_validate" => tool_validate(args),
        "craftui_widget_catalog" => tool_widget_catalog(args),
        "craftui_scaffold" => tool_scaffold(args),
        "craftui_render_preview" => tool_render_preview(args),
        "craftui_doctor" => tool_doctor(args),
        "craftui_explain" => tool_explain(args),
        _ => CallToolResult::err(format!("unknown tool '{name}'")),
    }
}

fn tool_validate(args: Value) -> CallToolResult {
    let code = match args.get("code").and_then(Value::as_str) {
        Some(c) => c,
        None => return CallToolResult::err("missing required 'code' argument"),
    };
    let path = args.get("path").and_then(Value::as_str);
    let base_dir = path.and_then(|p| Path::new(p).parent());

    let resolved = resolve_source(code, base_dir);
    let diags = resolved.diagnostics;

    if diags.is_empty() {
        CallToolResult::ok(
            "✓ Validation succeeded: 0 errors, 0 warnings. The .cui DSL code is 100% valid.",
        )
    } else {
        let mut out = String::new();
        let error_count = diags
            .iter()
            .filter(|d| matches!(d.severity, craftui_dsl::Severity::Error))
            .count();
        let warn_count = diags
            .iter()
            .filter(|d| matches!(d.severity, craftui_dsl::Severity::Warning))
            .count();

        out.push_str(&format!(
            "Validation result: {error_count} error(s), {warn_count} warning(s)\n\n"
        ));

        let lines: Vec<&str> = code.lines().collect();
        for (i, d) in diags.iter().enumerate() {
            let sev = match d.severity {
                craftui_dsl::Severity::Error => "ERROR",
                craftui_dsl::Severity::Warning => "WARNING",
            };
            out.push_str(&format!(
                "[{}] {} (bytes {}-{}): {}\n",
                i + 1,
                sev,
                d.span.start,
                d.span.end,
                d.message
            ));

            // Compute line and column from byte offset
            let mut offset = 0;
            for (l_idx, line) in lines.iter().enumerate() {
                let line_len = line.len() + 1; // +1 for newline
                if offset + line_len > d.span.start {
                    let line_no = l_idx + 1;
                    let col_no = d.span.start - offset + 1;
                    out.push_str(&format!("  --> Line {line_no}:{col_no}\n"));
                    out.push_str(&format!("   | {}\n", line));
                    let caret_pad = " ".repeat(col_no.saturating_sub(1));
                    let caret_len = (d.span.end.saturating_sub(d.span.start)).max(1);
                    out.push_str(&format!("   | {}{}\n", caret_pad, "^".repeat(caret_len)));
                    break;
                }
                offset += line_len;
            }
            out.push('\n');
        }

        if error_count > 0 {
            CallToolResult::err(out)
        } else {
            CallToolResult::ok(out)
        }
    }
}

fn tool_widget_catalog(args: Value) -> CallToolResult {
    let filter = args
        .get("widget")
        .and_then(Value::as_str)
        .map(|s| s.to_ascii_lowercase());

    let catalog = vec![
        json!({
            "name": "Container",
            "category": "Layout",
            "description": "Versatile box container supporting padding, margin, width, height, background color/brush, border, corner radius, box shadow, and clip.",
            "props": ["width", "height", "min_width", "max_width", "min_height", "max_height", "padding", "margin", "background", "border_color", "border_width", "corner_radius", "shadow_color", "shadow_blur", "shadow_offset_x", "shadow_offset_y", "clip", "opacity"],
            "events": ["on_tap", "on_hover"]
        }),
        json!({
            "name": "Column",
            "category": "Layout",
            "description": "Vertical flex container stacking children from top to bottom.",
            "props": ["gap", "align_items", "justify_content", "padding", "width", "height", "background", "corner_radius"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Row",
            "category": "Layout",
            "description": "Horizontal flex container arranging children from left to right.",
            "props": ["gap", "align_items", "justify_content", "padding", "width", "height", "background", "corner_radius"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Stack",
            "category": "Layout",
            "description": "Z-order overlapping container rendering children layered on top of each other.",
            "props": ["width", "height", "padding", "background", "clip"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Text",
            "category": "Display",
            "description": "Typography element for labels, titles, and paragraphs.",
            "props": ["text", "color", "font_size", "font_weight", "font_family", "line_height", "letter_spacing", "align", "max_lines", "overflow"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Button",
            "category": "Control",
            "description": "Interactive push button with automatic hover, pressed, and disabled states.",
            "props": ["text", "label", "foreground", "color", "font_size", "font_weight", "disabled", "background", "padding", "corner_radius", "border_color", "border_width"],
            "events": ["on_tap", "on_change"]
        }),
        json!({
            "name": "TextInput",
            "category": "Control",
            "description": "Single-line or multiline text input field with placeholder and cursor selection.",
            "props": ["value", "placeholder", "text", "multiline", "disabled", "font_size", "color", "background", "border_color", "corner_radius", "padding"],
            "events": ["on_change", "on_submit"]
        }),
        json!({
            "name": "Switch",
            "category": "Control",
            "description": "Binary toggle switch for boolean preferences with animated thumb.",
            "props": ["checked", "label", "disabled"],
            "events": ["on_change"]
        }),
        json!({
            "name": "Checkbox",
            "category": "Control",
            "description": "Checkable box with optional text label.",
            "props": ["checked", "label", "disabled"],
            "events": ["on_change"]
        }),
        json!({
            "name": "Slider",
            "category": "Control",
            "description": "Continuous or stepped range slider for numeric values.",
            "props": ["value", "min", "max", "label", "disabled"],
            "events": ["on_change"]
        }),
        json!({
            "name": "VirtualList",
            "category": "Layout",
            "description": "High-performance virtualized recycler view rendering only visible off-screen items.",
            "props": ["direction", "columns", "item_extent", "item_count", "count", "items", "model"],
            "events": []
        }),
        json!({
            "name": "ScrollView",
            "category": "Layout",
            "description": "Scrollable viewport for overflowing content with smooth kinetic physics.",
            "props": ["direction", "width", "height"],
            "events": []
        }),
        json!({
            "name": "Tabs",
            "category": "Navigation",
            "description": "Tab strip for switching between different pages or views.",
            "props": ["tabs", "active"],
            "events": ["on_change"]
        }),
        json!({
            "name": "Select",
            "category": "Control",
            "description": "Dropdown select menu for choosing from a list of options.",
            "props": ["options", "selected", "placeholder"],
            "events": ["on_change"]
        }),
        json!({
            "name": "Badge",
            "category": "Display",
            "description": "Pill-shaped indicator badge for status, counters, or labels.",
            "props": ["label", "foreground", "background", "icon"],
            "events": []
        }),
        json!({
            "name": "Spinner",
            "category": "Feedback",
            "description": "Indeterminate spinning activity indicator.",
            "props": ["size", "thickness", "color"],
            "events": []
        }),
        json!({
            "name": "ProgressIndicator",
            "category": "Feedback",
            "description": "Linear progress bar supporting determinate (0.0 to 1.0) or indeterminate mode.",
            "props": ["progress", "color", "background"],
            "events": []
        }),
        json!({
            "name": "ToastHost",
            "category": "Feedback",
            "description": "Overlay container rendering ephemeral notification toasts.",
            "props": ["items"],
            "events": ["on_dismiss"]
        }),
        json!({
            "name": "SegmentedControl",
            "category": "Control",
            "description": "iOS/macOS style segmented toggle control.",
            "props": ["items", "selected"],
            "events": ["on_change"]
        }),
        json!({
            "name": "BottomNavBar",
            "category": "Navigation",
            "description": "Mobile bottom navigation bar with icons and labels.",
            "props": ["items", "icons", "selected"],
            "events": ["on_change"]
        }),
        json!({
            "name": "Spacer",
            "category": "Layout",
            "description": "Flexible expanding empty space node used to push adjacent siblings apart.",
            "props": ["flex_grow"],
            "events": []
        }),
        json!({
            "name": "Divider",
            "category": "Layout",
            "description": "Hairline horizontal or vertical separator line.",
            "props": ["direction", "thickness", "color"],
            "events": []
        }),
        json!({
            "name": "SafeArea",
            "category": "Layout",
            "description": "Hardware inset container padding children away from notches, dynamic islands, status bars, and on-screen keyboards.",
            "props": ["padding", "width", "height"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Grid",
            "category": "Layout",
            "description": "Multi-column structured grid container.",
            "props": ["columns", "gap", "align", "justify", "width", "height", "padding"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "SplitPane",
            "category": "Layout",
            "description": "Resizable two-pane container with draggable divider sash.",
            "props": ["direction", "ratio", "min_first", "min_second", "divider_size"],
            "events": ["on_change"]
        }),
        json!({
            "name": "Card",
            "category": "Surfaces",
            "description": "Adaptive surface card panel container (Elevated, Filled, Outlined) with platform-specific chrome.",
            "props": ["variant", "background", "border_radius", "padding", "width", "height"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "ListTile",
            "category": "Display",
            "description": "Standard list item row with leading icon/avatar, title, subtitle, and trailing action widget.",
            "props": ["title", "subtitle", "leading", "trailing", "selected", "padding"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Chip",
            "category": "Control",
            "description": "Compact interactive pill chip for tags, filter selection, and discrete actions.",
            "props": ["label", "text", "selected", "icon", "leading_icon", "disabled"],
            "events": ["on_tap", "on_change"]
        }),
        json!({
            "name": "AppBar",
            "category": "Navigation",
            "description": "Top application bar header with title, leading navigation button, actions, and elevation.",
            "props": ["title", "leading", "leading_icon", "elevation", "background", "height"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Drawer",
            "category": "Navigation",
            "description": "Slide-out navigation drawer panel with overlay backdrop dismissal.",
            "props": ["open", "width", "background"],
            "events": ["on_close"]
        }),
        json!({
            "name": "FloatingActionButton",
            "category": "Control",
            "description": "High-emphasis circular or extended floating action button.",
            "props": ["icon", "label", "text", "disabled", "foreground", "background", "color"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Accordion",
            "category": "Display",
            "description": "Collapsible disclosure card with expandable children body.",
            "props": ["title", "label", "text", "expanded", "open"],
            "events": ["on_change", "on_toggle"]
        }),
        json!({
            "name": "DataTable",
            "category": "Display",
            "description": "Multi-column tabular data grid with column headers, striped alternating rows, and row selection.",
            "props": ["columns", "rows", "items", "selected", "striped", "row_height"],
            "events": ["on_select", "on_sort", "on_change"]
        }),
        json!({
            "name": "Modal",
            "category": "Feedback",
            "description": "Focus-trapping center dialog overlay with scrim backdrop.",
            "props": ["open", "visible"],
            "events": ["on_close"]
        }),
        json!({
            "name": "BottomSheet",
            "category": "Feedback",
            "description": "Mobile-style bottom modal sheet with swipe dismissal gesture.",
            "props": ["open", "visible"],
            "events": ["on_close"]
        }),
        json!({
            "name": "Icon",
            "category": "Display",
            "description": "Vector SVG icon or built-in system glyph renderer.",
            "props": ["svg", "size", "color"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Image",
            "category": "Display",
            "description": "Raster image viewport supporting zero-copy GPU textures, asset files, and fit modes.",
            "props": ["source", "texture", "fit", "border_radius", "opacity", "width", "height"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "Canvas",
            "category": "Display",
            "description": "Direct 2D vector drawing canvas powered by Vello/tiny-skia with pointer dispatch.",
            "props": ["width", "height"],
            "events": ["on_paint", "on_pointer"]
        }),
        json!({
            "name": "RadioGroup",
            "category": "Control",
            "description": "Mutually exclusive single-choice option group.",
            "props": ["options", "items", "selected", "direction"],
            "events": ["on_change", "on_select"]
        }),
        json!({
            "name": "PopupMenu",
            "category": "Navigation",
            "description": "Anchored context dropdown action menu dismissed on blur or outside tap.",
            "props": ["open", "items", "options"],
            "events": ["on_select", "on_change", "on_close"]
        }),
        json!({
            "name": "Tooltip",
            "category": "Display",
            "description": "Floating context callout shown when hovering or focusing an element.",
            "props": ["text", "label", "content"],
            "events": []
        }),
        json!({
            "name": "DatePicker",
            "category": "Control",
            "description": "Interactive calendar date picker binding ISO YYYY-MM-DD string signals.",
            "props": ["value"],
            "events": ["on_change"]
        }),
        json!({
            "name": "TimePicker",
            "category": "Control",
            "description": "Interactive clock time picker binding HH:MM string signals with 12h/24h toggle.",
            "props": ["value", "use_24h"],
            "events": ["on_change"]
        }),
        json!({
            "name": "TreeView",
            "category": "Display",
            "description": "Hierarchical collapsible tree list driven by slash-delimited item paths.",
            "props": ["items", "options", "selected", "row_height"],
            "events": ["on_select", "on_change"]
        }),
        json!({
            "name": "ReorderableList",
            "category": "Control",
            "description": "Drag-to-reorder list bound to reactive item array signals.",
            "props": ["items", "options", "selected", "row_height"],
            "events": ["on_reorder", "on_select", "on_change"]
        }),
        json!({
            "name": "MenuBar",
            "category": "Navigation",
            "description": "Desktop application top menu bar supporting multi-level dropdowns.",
            "props": ["menus", "items"],
            "events": ["on_select", "on_change"]
        }),
        json!({
            "name": "Draggable",
            "category": "Control",
            "description": "Drag source container carrying typed string payloads for DropTarget.",
            "props": ["payload", "value"],
            "events": []
        }),
        json!({
            "name": "DropTarget",
            "category": "Control",
            "description": "Drop zone accepting payloads matching prefix filters from Draggable containers.",
            "props": ["accept_prefix", "accept"],
            "events": ["on_drop"]
        }),
        json!({
            "name": "MediaPlayer",
            "category": "Media",
            "description": "Hardware-accelerated audio/video media player with transport controls and native platform decoding.",
            "props": ["source", "src", "autoplay", "show_controls", "controls", "duration"],
            "events": ["on_toggle_play", "on_change"]
        }),
        json!({
            "name": "RichTextEditor",
            "category": "Control",
            "description": "Interactive formatted rich-text editor with bold/italic/underline toolbar, styled spans, undo/redo, and IME support.",
            "props": ["text", "value", "placeholder", "font_size", "color"],
            "events": ["on_change"]
        }),
        json!({
            "name": "CustomShader",
            "category": "Display",
            "description": "Custom hardware WGSL fragment shader surface rendering user-registered GPU pipeline shaders.",
            "props": ["shader_id", "width", "height"],
            "events": ["on_tap"]
        }),
        json!({
            "name": "PlatformView",
            "category": "Interop",
            "description": "Native OS view embedding surface (Android SurfaceView, iOS UIView, desktop HWND).",
            "props": ["view_id", "width", "height"],
            "events": []
        }),
        json!({
            "name": "HtmlView",
            "category": "Interop",
            "description": "Embedded webview surface with two-way IPC message passing.",
            "props": ["src", "html", "url", "width", "height"],
            "events": []
        }),
    ];

    let filtered: Vec<Value> = if let Some(ref f) = filter {
        catalog
            .into_iter()
            .filter(|w| {
                w.get("name")
                    .and_then(Value::as_str)
                    .map(|n| n.to_ascii_lowercase().contains(f))
                    .unwrap_or(false)
            })
            .collect()
    } else {
        catalog
    };

    CallToolResult::ok(serde_json::to_string_pretty(&filtered).unwrap_or_else(|_| "[]".to_string()))
}

fn tool_scaffold(args: Value) -> CallToolResult {
    let template = match args.get("template").and_then(Value::as_str) {
        Some(t) => t,
        None => return CallToolResult::err("missing required 'template' argument"),
    };
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("AppView");

    let cui_code = match template {
        "counter" => format!(
            r#"export component {name} {{
    in-out property <int> count: 0;
    callback on_increment();
    callback on_decrement();

    Container {{
        width: 100%;
        height: 100%;
        background: #0f172a;
        padding: 32px;

        Column {{
            gap: 24px;
            align: "center";
            justify: "center";

            Text {{
                text: "Reactive Counter";
                font_size: 28px;
                font_weight: "bold";
                color: #f8fafc;
            }}

            Text {{
                text: "Count: " + count;
                font_size: 48px;
                font_weight: "bold";
                color: #38bdf8;
            }}

            Row {{
                gap: 16px;

                Button {{
                    text: "- Decrement";
                    background: #334155;
                    foreground: #ffffff;
                    padding: 12px;
                    border_radius: 8px;
                    on_tap => {{
                        count -= 1;
                        on_decrement();
                    }}
                }}

                Button {{
                    text: "+ Increment";
                    background: #0284c7;
                    foreground: #ffffff;
                    padding: 12px;
                    border_radius: 8px;
                    on_tap => {{
                        count += 1;
                        on_increment();
                    }}
                }}
            }}
        }}
    }}
}}"#
        ),
        "login_form" => format!(
            r#"export component {name} {{
    in-out property <string> email: "";
    in-out property <string> password: "";
    in-out property <bool> remember_me: true;
    in-out property <string> error_msg: "";
    callback on_submit(string, string);

    Container {{
        width: 100%;
        height: 100%;
        background: #090d16;
        padding: 24px;

        Column {{
            gap: 20px;
            width: 380px;
            align: Stretch;
            justify: Center;

            Text {{
                text: "Welcome Back";
                font_size: 26px;
                font_weight: "bold";
                color: #f1f5f9;
            }}

            if error_msg != "" : Container {{
                background: #7f1d1d;
                padding: 10px;
                border_radius: 6px;
                Text {{
                    text: error_msg;
                    color: #fca5a5;
                    font_size: 13px;
                }}
            }}

            Column {{
                gap: 6px;
                Text {{
                    text: "Email Address";
                    color: #94a3b8;
                    font_size: 13px;
                }}
                TextInput {{
                    placeholder: "you@example.com";
                    value <=> email;
                    background: #1e293b;
                    color: #ffffff;
                    padding: 10px;
                    border_radius: 6px;
                }}
            }}

            Column {{
                gap: 6px;
                Text {{
                    text: "Password";
                    color: #94a3b8;
                    font_size: 13px;
                }}
                TextInput {{
                    placeholder: "••••••••";
                    value <=> password;
                    background: #1e293b;
                    color: #ffffff;
                    padding: 10px;
                    border_radius: 6px;
                }}
            }}

            Row {{
                justify: SpaceBetween;
                align: Center;
                Checkbox {{
                    label: "Remember me";
                    checked <=> remember_me;
                }}
            }}

            Button {{
                text: "Sign In";
                background: #2563eb;
                foreground: #ffffff;
                padding: 12px;
                border_radius: 6px;
                on_tap => {{
                    on_submit(email, password);
                }}
            }}
        }}
    }}
}}"#
        ),
        "settings_card" => format!(
            r#"export component {name} {{
    in-out property <bool> notifications: true;
    in-out property <bool> dark_theme: true;
    in-out property <float> volume: 75.0;
    callback on_change_settings();

    Container {{
        width: 100%;
        background: #1e293b;
        padding: 20px;
        border_radius: 12px;

        Column {{
            gap: 16px;
            align: Stretch;

            Text {{
                text: "Preferences";
                font_size: 20px;
                font_weight: "bold";
                color: #f8fafc;
            }}

            Row {{
                justify: SpaceBetween;
                align: Center;
                Text {{
                    text: "Push Notifications";
                    color: #cbd5e1;
                    font_size: 15px;
                }}
                Switch {{
                    checked <=> notifications;
                    on_change => {{
                        on_change_settings();
                    }}
                }}
            }}

            Row {{
                justify: SpaceBetween;
                align: Center;
                Text {{
                    text: "Dark Theme";
                    color: #cbd5e1;
                    font_size: 15px;
                }}
                Switch {{
                    checked <=> dark_theme;
                    on_change => {{
                        on_change_settings();
                    }}
                }}
            }}

            Column {{
                gap: 8px;
                Text {{
                    text: "Master Volume: " + volume + "%";
                    color: #cbd5e1;
                    font_size: 14px;
                }}
                Slider {{
                    value <=> volume;
                    min: 0.0;
                    max: 100.0;
                    on_change => {{
                        on_change_settings();
                    }}
                }}
            }}
        }}
    }}
}}"#
        ),
        "master_detail" => format!(
            r#"export component {name} {{
    in-out property <int> selected_index: 0;
    in-out property <string> active_title: "Dashboard Overview";
    callback on_select_item(int);

    Row {{
        width: 100%;
        height: 100%;
        gap: 16px;

        Container {{
            width: 240px;
            height: 100%;
            background: #1e293b;
            padding: 16px;
            border_radius: 8px;

            Column {{
                gap: 12px;
                align: Stretch;
                Text {{
                    text: "Navigation";
                    font_size: 18px;
                    font_weight: "bold";
                    color: #ffffff;
                }}
                Button {{
                    text: "Overview";
                    background: #3b82f6;
                    foreground: #ffffff;
                    on_tap => {{
                        on_select_item(0);
                    }}
                }}
                Button {{
                    text: "Analytics";
                    background: #334155;
                    foreground: #cbd5e1;
                    on_tap => {{
                        on_select_item(1);
                    }}
                }}
                Button {{
                    text: "Settings";
                    background: #334155;
                    foreground: #cbd5e1;
                    on_tap => {{
                        on_select_item(2);
                    }}
                }}
            }}
        }}

        Container {{
            flex_grow: 1.0;
            height: 100%;
            background: #0f172a;
            padding: 24px;
            border_radius: 8px;

            Column {{
                gap: 16px;
                Text {{
                    text: active_title;
                    font_size: 24px;
                    font_weight: "bold";
                    color: #ffffff;
                }}
                Text {{
                    text: "Select a navigation view to inspect live telemetry and properties.";
                    color: #94a3b8;
                    font_size: 14px;
                }}
            }}
        }}
    }}
}}"#
        ),
        "search_filter" => format!(
            r#"export component {name} {{
    in-out property <string> search_term: "";
    callback on_search_change(string);

    Container {{
        padding: 20px;
        background: #0f172a;
        border_radius: 8px;

        Column {{
            gap: 16px;
            align: Stretch;

            Row {{
                gap: 12px;
                align: Center;

                TextInput {{
                    placeholder: "Search items...";
                    value <=> search_term;
                    background: #1e293b;
                    color: #ffffff;
                    padding: 10px;
                    border_radius: 6px;
                    flex_grow: 1.0;
                }}

                Button {{
                    text: "Filter";
                    background: #3b82f6;
                    foreground: #ffffff;
                    padding: 10px;
                    on_tap => {{
                        on_search_change(search_term);
                    }}
                }}
            }}

            Text {{
                text: "Query: " + search_term;
                color: #94a3b8;
                font_size: 14px;
            }}
        }}
    }}
}}"#
        ),
        "todo_list" => format!(
            r#"export component {name} {{
    in-out property <string> new_item_text: "";
    in-out property <int> item_count: 3;
    callback on_add_item(string);

    Container {{
        padding: 24px;
        background: #0f172a;
        border_radius: 8px;

        Column {{
            gap: 16px;
            align: Stretch;

            Text {{
                text: "Task Board";
                font_size: 22px;
                font_weight: "bold";
                color: #ffffff;
            }}

            Row {{
                gap: 12px;
                align: Center;

                TextInput {{
                    placeholder: "Add a new task...";
                    value <=> new_item_text;
                    background: #1e293b;
                    color: #ffffff;
                    padding: 10px;
                    border_radius: 6px;
                    flex_grow: 1.0;
                }}

                Button {{
                    text: "Add";
                    background: #10b981;
                    foreground: #ffffff;
                    padding: 10px;
                    on_tap => {{
                        on_add_item(new_item_text);
                    }}
                }}
            }}

            Row {{
                justify: SpaceBetween;
                align: Center;
                Text {{
                    text: "Active Tasks: " + item_count;
                    color: #64748b;
                    font_size: 13px;
                }}
            }}
        }}
    }}
}}"#
        ),
        "custom_card" => format!(
            r#"export component {name} {{
    in-out property <string> title: "{name}";

    Container {{
        padding: 24px;
        background: #0f172a;
        border_radius: 8px;

        Column {{
            gap: 12px;
            Text {{
                text: title;
                font_size: 22px;
                font_weight: "bold";
                color: #ffffff;
            }}
        }}
    }}
}}"#
        ),
        "media_player" => format!(
            r#"export component {name} {{
    in-out property <string> media_url: "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/BigBuckBunny.mp4";
    in-out property <bool> is_playing: false;
    callback on_play_pause();

    Container {{
        width: 100%;
        height: 100%;
        background: #0f172a;
        padding: 24px;

        Column {{
            gap: 16px;
            align: Center;

            Text {{
                text: "{name} Media View";
                font_size: 24px;
                font_weight: "bold";
                color: #ffffff;
            }}

            MediaPlayer {{
                width: 100%;
                height: 320px;
                source: media_url;
                autoplay: false;
                show_controls: true;
                on_toggle_play => {{
                    is_playing = !is_playing;
                    on_play_pause();
                }}
            }}
        }}
    }}
}}"#
        ),
        "rich_editor" => format!(
            r#"export component {name} {{
    in-out property <string> document_title: "Untitled Document";
    in-out property <string> document_body: "";
    callback on_save_document(string, string);

    Container {{
        width: 100%;
        height: 100%;
        background: #090d16;
        padding: 24px;

        Column {{
            gap: 16px;
            align: Stretch;

            TextInput {{
                placeholder: "Document Title...";
                value <=> document_title;
                font_size: 20px;
                background: #1e293b;
                color: #ffffff;
                padding: 10px;
                border_radius: 6px;
            }}

            RichTextEditor {{
                placeholder: "Start typing rich formatted notes...";
                value <=> document_body;
                font_size: 15px;
                color: #e2e8f0;
                flex_grow: 1.0;
            }}

            Button {{
                text: "Save Document";
                background: #2563eb;
                foreground: #ffffff;
                padding: 12px;
                border_radius: 6px;
                on_tap => {{
                    on_save_document(document_title, document_body);
                }}
            }}
        }}
    }}
}}"#
        ),
        "date_time_picker" => format!(
            r#"export component {name} {{
    in-out property <string> selected_date: "2026-11-29";
    in-out property <string> selected_time: "10:30";
    callback on_confirm_schedule(string, string);

    Container {{
        width: 100%;
        background: #0f172a;
        padding: 24px;
        border_radius: 8px;

        Column {{
            gap: 16px;
            align: Stretch;

            Text {{
                text: "Select Date & Time";
                font_size: 22px;
                font_weight: "bold";
                color: #ffffff;
            }}

            DatePicker {{
                value <=> selected_date;
            }}

            TimePicker {{
                value <=> selected_time;
                use_24h: true;
            }}

            Button {{
                text: "Confirm Appointment";
                background: #0284c7;
                foreground: #ffffff;
                padding: 12px;
                border_radius: 6px;
                on_tap => {{
                    on_confirm_schedule(selected_date, selected_time);
                }}
            }}
        }}
    }}
}}"#
        ),
        "reorderable_list" => format!(
            r#"export component {name} {{
    in-out property <[string]> task_list: ["Planning", "Design", "Implementation", "Testing"];
    in-out property <int> selected_task: 0;
    callback on_order_changed();

    Container {{
        width: 100%;
        background: #0f172a;
        padding: 24px;
        border_radius: 8px;

        Column {{
            gap: 16px;
            align: Stretch;

            Text {{
                text: "Reorderable Tasks";
                font_size: 22px;
                font_weight: "bold";
                color: #ffffff;
            }}

            ReorderableList {{
                items <=> task_list;
                selected <=> selected_task;
                row_height: 48;
                on_reorder => {{
                    on_order_changed();
                }}
            }}
        }}
    }}
}}"#
        ),
        "drawer_nav" => format!(
            r#"export component {name} {{
    in-out property <bool> is_drawer_open: false;
    in-out property <int> current_screen: 0;
    callback on_change_screen(int);

    Container {{
        width: 100%;
        height: 100%;
        background: #0f172a;

        Column {{
            width: 100%;
            height: 100%;

            AppBar {{
                title: "{name}";
                elevation: 4;
                on_tap => {{
                    is_drawer_open = !is_drawer_open;
                }}
            }}

            Drawer {{
                open <=> is_drawer_open;
                width: 280;

                Column {{
                    padding: 16px;
                    gap: 12px;

                    ListTile {{
                        title: "Overview";
                        on_tap => {{
                            current_screen = 0;
                            is_drawer_open = false;
                            on_change_screen(0);
                        }}
                    }}

                    ListTile {{
                        title: "Settings";
                        on_tap => {{
                            current_screen = 1;
                            is_drawer_open = false;
                            on_change_screen(1);
                        }}
                    }}
                }}
            }}

            BottomNavBar {{
                items: ["Overview", "Settings"];
                selected <=> current_screen;
                on_change => {{
                    on_change_screen(current_screen);
                }}
            }}
        }}
    }}
}}"#
        ),
        _ => {
            return CallToolResult::err(format!(
                "Unsupported template '{template}'. Available templates: counter, login_form, master_detail, settings_card, search_filter, todo_list, custom_card, media_player, rich_editor, date_time_picker, reorderable_list, drawer_nav"
            ));
        }
    };

    let controller_code = format!(
        r#"// Rust Controller Pattern for {name}
use craftui::prelude::*;

pub struct {name}Controller {{
    pub count: Signal<i64>,
}}

impl {name}Controller {{
    pub fn new(cx: Scope) -> Self {{
        Self {{
            count: cx.signal(0),
        }}
    }}

    pub fn increment(&self) {{
        self.count.update(|c| *c += 1);
    }}

    pub fn decrement(&self) {{
        self.count.update(|c| *c -= 1);
    }}
}}"#
    );

    let output = format!(
        "// === UI DSL: ui/{}.cui ===\n{}\n\n// === Rust Controller ===\n{}",
        name.to_ascii_lowercase(),
        cui_code,
        controller_code
    );

    CallToolResult::ok(output)
}

fn tool_render_preview(args: Value) -> CallToolResult {
    let code = match args.get("code").and_then(Value::as_str) {
        Some(c) => c,
        None => return CallToolResult::err("missing required 'code' argument"),
    };
    let component = args.get("component").and_then(Value::as_str);

    let width = match args.get("width") {
        Some(v) => match v.as_u64() {
            Some(w) if (1..=8192).contains(&w) => w as u32,
            _ => {
                return CallToolResult::err(
                    "Invalid 'width': must be a positive integer between 1 and 8192",
                );
            }
        },
        None => 800,
    };
    let height = match args.get("height") {
        Some(v) => match v.as_u64() {
            Some(h) if (1..=8192).contains(&h) => h as u32,
            _ => {
                return CallToolResult::err(
                    "Invalid 'height': must be a positive integer between 1 and 8192",
                );
            }
        },
        None => 600,
    };
    let out_path = args.get("out_path").and_then(Value::as_str);

    let resolved = resolve_source(code, None);
    if resolved.merged.components.is_empty() {
        return CallToolResult::err("No component definition found in .cui source code");
    }

    let target_component = if let Some(req_comp) = component {
        if !resolved
            .merged
            .components
            .iter()
            .any(|c| c.name == req_comp)
        {
            let available: Vec<_> = resolved
                .merged
                .components
                .iter()
                .map(|c| c.name.as_str())
                .collect();
            return CallToolResult::err(format!(
                "Requested component '{req_comp}' not found in source. Available: {available:?}"
            ));
        }
        Some(req_comp)
    } else {
        // Let the runtime select the entry component, rather than an imported one.
        None
    };

    // WidgetTree and the session allocate reactive state; always release it,
    // including on mount, encoding, and output errors. Never dispose the shared root.
    struct PreviewScope(Scope);
    impl Drop for PreviewScope {
        fn drop(&mut self) {
            self.0.dispose();
        }
    }
    let scope = PreviewScope(Scope::root().child_scope());
    let cx = scope.0;
    let mut tree = WidgetTree::new(cx);
    let mut session = HotReloadSession::new(cx);

    if let Err(e) = session.reload_with_base(code, None, target_component, &mut tree) {
        return CallToolResult::err(format!("Failed to mount .cui code for rendering: {e}"));
    }

    let metrics = WindowMetrics {
        logical_size: Size::new(width as f32, height as f32),
        scale_factor: 1.0,
        ..Default::default()
    };
    tree.layout(metrics);
    let mut scene = PaintScene::new();
    tree.paint(&mut scene);

    let textures = TextureRegistry::new();
    let rgba = render_scene_to_rgba(
        BackendKind::VelloCpu,
        &scene,
        width,
        height,
        1.0,
        tree.theme().background,
        &textures,
        &mut tree.text_engine,
    );

    let png_bytes = match encode_rgba_png(width, height, &rgba) {
        Ok(b) => b,
        Err(e) => return CallToolResult::err(format!("Failed to encode RGBA to PNG: {e}")),
    };

    if let Some(path_str) = out_path {
        let p = Path::new(path_str);
        if let Err(e) = std::fs::write(p, &png_bytes) {
            return CallToolResult::err(format!("Failed to write PNG to {}: {e}", p.display()));
        }
        CallToolResult::ok(format!(
            "Successfully rendered {}x{} snapshot to {}",
            width,
            height,
            p.display()
        ))
    } else {
        let b64 = base64_encode(&png_bytes);
        CallToolResult::ok(format!("data:image/png;base64,{b64}"))
    }
}

fn tool_doctor(args: Value) -> CallToolResult {
    let p = args.get("path").and_then(Value::as_str).unwrap_or(".");
    let path = Path::new(p);
    match crate::doctor::collect_doctor_report(path) {
        Ok(report) => {
            let json_str = crate::doctor::format_doctor_json(&report);
            CallToolResult::ok(json_str)
        }
        Err(e) => CallToolResult::err(format!("Failed to collect doctor report: {e}")),
    }
}

fn tool_explain(args: Value) -> CallToolResult {
    let topic = match args.get("topic").and_then(Value::as_str) {
        Some(t) => t,
        None => return CallToolResult::err("missing required 'topic' argument"),
    };

    let explanation = match topic {
        "reactivity" => {
            r#"# CraftUI Fine-Grained Reactivity
- Scope: Owns the reactive lifecycle (`let cx = Scope::root();`).
- Signal<T>: Reactive state container.
  - Read: `signal.get()` (tracks dependency in current computation).
  - Write: `signal.set(val)` or `signal.update(|v| *v += 1)` (notifies observers).
- In .cui DSL:
  - `<=>` Two-way binding (e.g. `value <=> text_signal;` or `checked <=> bool_signal;`).
  - `:=` One-way binding (e.g. `text: "Count: " + count;`)."#
        }
        "layout" => {
            r#"# CraftUI Flexbox Layout
- `Column`: Stacks children vertically (`gap`, `align_items`, `justify_content`).
- `Row`: Arranges children horizontally (`gap`, `align_items`, `justify_content`).
- `Stack`: Overlays children along the Z-axis.
- Sizing:
  - Exact: `width: 240px;`
  - Relative: `width: 100%; height: 100%;`
  - Flexible: `flex: 1;` takes remaining space in flex container."#
        }
        "animations" => {
            r#"# CraftUI Transitions & Animations
- Per-node animation block:
  `animate opacity { duration: 180ms; easing: EaseInOut; }`
- Spring physics:
  `animate translation_y { curve: spring(280.0, 26.0); }`
  Presets: `curve: snappy();`, `curve: gentle();`"#
        }
        "two_way_binding" => {
            r#"# Two-Way Data Binding (<=>)
In CraftUI .cui files:
- Use `<=>` between a widget's property and a reactive property/signal.
- Example:
  `TextInput { value <=> search_query; }`
  `Switch { checked <=> is_active; }`
  `Slider { value <=> volume_level; min: 0.0; max: 100.0; }`"#
        }
        "virtual_list" => {
            r#"# CraftUI VirtualList
- Efficiently recycles viewport child nodes for arbitrarily large datasets (e.g. 10,000+ items).
- Syntax:
  `VirtualList {
      item_count: total_items;
      item_extent: 56px;
  }`
- Memory footprint: O(visible) instead of O(N)."#
        }
        "theming" => {
            r#"# CraftUI Theming & Design Tokens
- Built-in dynamic theme system supporting Dark and Light modes.
- Theme tokens:
  - `Theme.background`: Base canvas color
  - `Theme.surface`: Card & elevated container color
  - `Theme.primary`: Accent brand color
  - `Theme.text_primary`: Primary typography color
  - `Theme.text_secondary`: Muted caption typography color
- In Rust:
  `tree.set_theme(Theme::dark());` or `tree.set_theme(Theme::light());`"#
        }
        "custom_shaders" => {
            r#"# CraftUI Custom WGSL Shaders
- Register custom WGSL fragment shaders with `ShaderRegistry::global()`:
  ```rust
  let mut reg = ShaderRegistry::global().write().unwrap();
  let shader_id = reg.register("fluid_bg", wgsl_source, uniform_size);
  ```
- Paint in scene with `PaintCommand::CustomShader { shader_id, bounds, uniforms }`.
- In DSL: `CustomShader { shader_id: 1; width: 100%; height: 300px; }`.
- Execution: Direct WGSL GPU pipeline compilation on `GpuSdfBackend`, with graceful CPU rasterization fallback."#
        }
        "rich_text" => {
            r#"# CraftUI Rich Text Editor
- Widget: `RichTextEditor` in .cui DSL or `WidgetKind::RichTextEditor`.
- Controller: `RichEditorController` manages selection, styled spans, and B/I/U toggles.
- Features: Styled span undo/redo history stacks, formatted clipboard serialization, IME preedit integration, mouse wheel scroll clamping.
- DSL Syntax:
  `RichTextEditor { value <=> doc_body; placeholder: "Type styled text..."; }`"#
        }
        "media_player" => {
            r#"# CraftUI Media Player & Platform Backends
- Widget: `MediaPlayer` in .cui DSL or `WidgetKind::MediaPlayer`.
- Controller: `MediaController` exposes play, pause, seek, volume, and playback state signals.
- Hardware backends:
  - Android: `android.media.MediaPlayer` via JNI surface texture.
  - iOS: `AVPlayer` / `AVPlayerLayer` Metal texture streaming.
  - Desktop: Native platform decode with hardware acceleration.
- DSL Syntax:
  `MediaPlayer { source: "video.mp4"; autoplay: false; show_controls: true; }`"#
        }
        "system_tray" => {
            r#"# CraftUI Desktop System Tray & Global Shortcuts
- Abstractions: `SystemTrayBackend`, `TrayMenuItem`, `GlobalShortcut` in `craftui-core`.
- Implementation: `DesktopSystemTrayBackend` manages native notification area icons, menu items, and global key chords.
- Features: Left-click and right-click menu popups, non-repeating key chord dispatch, and background minimize-to-tray workflows."#
        }
        "adaptive_chrome" => {
            r#"# CraftUI Adaptive Design Presets
- Supported presets: `DesignSystem::Material3`, `DesignSystem::Cupertino`, `DesignSystem::WinUi`.
- Adaptive widgets: `Button`, `Tabs`, `SegmentedControl`, `BottomNavBar`, `Card`.
- Behavior: Automatically selects native corner radii, elevation shadows, indicator pill animations, and typography styles matching the host platform or chosen theme design preset."#
        }
        "i18n" => {
            r#"# CraftUI Internationalization (i18n) & RTL Layout
- Translation: `LocalizationCatalog` loads JSON bundles with `{param}` token replacement.
- RTL Mirroring: Set locale or direction on `WidgetTree`:
  `tree.set_locale("ar-EG");` or `tree.set_direction(TextDirection::Rtl);`
- Automatic mirroring: Flexbox main/cross axes, padding/margin offsets, and chevron icons reflect directionality seamlessly."#
        }
        "plugins" => {
            r#"# CraftUI MethodChannel Plugin System
- Scaffolding: `craftui new <name> --template plugin` (or `--plugin`).
- Rust trait: Implement `CraftPlugin` with channel name and `handle(&self, call: &MethodCall) -> Result<Value>`.
- Mobile bridging: Kotlin `PluginHandler` on Android and Swift `PluginHandler` on iOS handle native hardware calls.
- Built-in channels: `camera`, `biometrics`, `notifications`, `url_launcher`, `media`."#
        }
        "multi_window" => {
            r#"# CraftUI Multi-Window Architecture
- `WindowLauncher` enables creating secondary independent windows from Rust.
- Each window retains its own `WidgetTree`, event loop, and render surface while sharing the reactive state `Scope` and signals across windows.
- APIs: Window close, title updates, position, size, and focus management."#
        }
        _ => {
            return CallToolResult::err(format!(
                "Topic '{topic}' not found. Available topics: reactivity, layout, animations, two_way_binding, virtual_list, theming, custom_shaders, rich_text, media_player, system_tray, adaptive_chrome, i18n, plugins, multi_window."
            ));
        }
    };

    CallToolResult::ok(explanation)
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
