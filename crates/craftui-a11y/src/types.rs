use craftui_core::{NodeId, Rect};
use serde::{Deserialize, Serialize};
use slotmap::Key;
use std::collections::HashMap;

/// Semantic UI element role mapped to `accesskit::Role`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum A11yRole {
    Window,
    #[default]
    Container,
    Label,
    Button,
    TextInput,
    MultilineTextInput,
    CheckBox,
    RadioButton,
    Switch,
    Slider,
    ComboBox,
    TabList,
    Tab,
    Menu,
    MenuItem,
    Tooltip,
    Divider,
    ProgressIndicator,
    Image,
    ScrollView,
    Canvas,
    Dialog,
    Alert,
    List,
    ListItem,
}

impl A11yRole {
    pub fn to_accesskit(self) -> accesskit::Role {
        match self {
            Self::Window => accesskit::Role::Window,
            Self::Container => accesskit::Role::GenericContainer,
            Self::Label => accesskit::Role::Label,
            Self::Button => accesskit::Role::Button,
            Self::TextInput => accesskit::Role::TextInput,
            Self::MultilineTextInput => accesskit::Role::MultilineTextInput,
            Self::CheckBox => accesskit::Role::CheckBox,
            Self::RadioButton => accesskit::Role::RadioButton,
            Self::Switch => accesskit::Role::Switch,
            Self::Slider => accesskit::Role::Slider,
            Self::ComboBox => accesskit::Role::ComboBox,
            Self::TabList => accesskit::Role::TabList,
            Self::Tab => accesskit::Role::Tab,
            Self::Menu => accesskit::Role::Menu,
            Self::MenuItem => accesskit::Role::MenuItem,
            Self::Tooltip => accesskit::Role::Tooltip,
            Self::Divider => accesskit::Role::Splitter,
            Self::ProgressIndicator => accesskit::Role::ProgressIndicator,
            Self::Image => accesskit::Role::Image,
            Self::ScrollView => accesskit::Role::ScrollView,
            Self::Canvas => accesskit::Role::Canvas,
            Self::Dialog => accesskit::Role::Dialog,
            Self::Alert => accesskit::Role::Alert,
            Self::List => accesskit::Role::List,
            Self::ListItem => accesskit::Role::ListItem,
        }
    }
}

/// Accessibility properties attached to a widget node.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct A11yMetadata {
    pub role: A11yRole,
    pub label: Option<String>,
    pub value: Option<String>,
    pub numeric_value: Option<f64>,
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
    pub checked: Option<bool>,
    pub disabled: bool,
    pub focusable: bool,
}

/// Snapshot node handed to [`A11yBridge`] after layout.
#[derive(Debug, Clone)]
pub struct A11ySnapshotNode {
    pub id: NodeId,
    pub bounds: Rect,
    pub meta: A11yMetadata,
    pub children: Vec<NodeId>,
}

/// High-level action decoded from `accesskit::ActionRequest`.
#[derive(Debug, Clone, PartialEq)]
pub enum A11yAction {
    Click(NodeId),
    Focus(NodeId),
    SetValue(NodeId, String),
    SetNumericValue(NodeId, f64),
    Increment(NodeId),
    Decrement(NodeId),
    ScrollIntoView(NodeId),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CachedA11yNode {
    pub is_root: bool,
    pub bounds: Rect,
    pub meta: A11yMetadata,
    pub children: Vec<NodeId>,
    pub window_title: String,
}

/// Boolean accessibility state flags serialized for native Android TalkBack & iOS VoiceOver bridges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct A11yFlags {
    pub focusable: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    pub disabled: bool,
    pub hidden: bool,
}

/// Platform-agnostic flattened accessibility node for Android `AccessibilityNodeProvider`
/// and iOS `UIAccessibilityContainer`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct A11yFlatNode {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub children: Vec<u64>,
    pub role: String,
    pub label: Option<String>,
    pub value: Option<String>,
    pub numeric_value: Option<f64>,
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub flags: A11yFlags,
}

impl A11yRole {
    /// Canonical lowercase role name shared by Android TalkBack, iOS VoiceOver, and Web ARIA.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Container => "container",
            Self::Label => "text",
            Self::Button => "button",
            Self::TextInput => "textbox",
            Self::MultilineTextInput => "multiline_textbox",
            Self::CheckBox => "checkbox",
            Self::RadioButton => "radio",
            Self::Switch => "switch",
            Self::Slider => "slider",
            Self::ComboBox => "combobox",
            Self::TabList => "tablist",
            Self::Tab => "tab",
            Self::Menu => "menu",
            Self::MenuItem => "menuitem",
            Self::Tooltip => "tooltip",
            Self::Divider => "divider",
            Self::ProgressIndicator => "progressbar",
            Self::Image => "image",
            Self::ScrollView => "scrollview",
            Self::Canvas => "canvas",
            Self::Dialog => "dialog",
            Self::Alert => "alert",
            Self::List => "list",
            Self::ListItem => "listitem",
        }
    }
}

/// Flatten hierarchical [`A11ySnapshotNode`]s into a JSON-serializable list suitable for JNI/C-ABI.
pub fn flatten_a11y_snapshot(
    snaps: &[A11ySnapshotNode],
    focused: Option<NodeId>,
) -> Vec<A11yFlatNode> {
    let mut parents: HashMap<u64, u64> = HashMap::new();
    for s in snaps {
        let pid = s.id.data().as_ffi();
        for c in &s.children {
            parents.insert(c.data().as_ffi(), pid);
        }
    }
    let focused_id = focused.map(|f| f.data().as_ffi());
    snaps
        .iter()
        .map(|s| {
            let id = s.id.data().as_ffi();
            A11yFlatNode {
                id,
                parent_id: parents.get(&id).copied(),
                children: s.children.iter().map(|c| c.data().as_ffi()).collect(),
                role: s.meta.role.as_str().to_string(),
                label: s.meta.label.clone(),
                value: s.meta.value.clone(),
                numeric_value: s.meta.numeric_value,
                min_value: s.meta.min_value,
                max_value: s.meta.max_value,
                x: s.bounds.x,
                y: s.bounds.y,
                width: s.bounds.width,
                height: s.bounds.height,
                flags: A11yFlags {
                    focusable: s.meta.focusable,
                    focused: focused_id == Some(id),
                    checked: s.meta.checked,
                    disabled: s.meta.disabled,
                    hidden: false,
                },
            }
        })
        .collect()
}
