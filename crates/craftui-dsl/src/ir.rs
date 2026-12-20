//! Shared typed intermediate representation (`GAP-DSL-01`) lowered from parsed `.cui` ASTs.
//!
//! Designed as the single canonical lowering pass feeding both AOT Rust codegen (`codegen.rs`)
//! and the hot-reload runtime interpreter (`craftui-runtime`).

use crate::ast::{
    ChildItem, ComponentDecl, CuiFile, ElementNode, EnumDecl, Expr, PropertyDecl, StructDecl,
};
use serde::{Deserialize, Serialize};

/// Canonical lowered `.cui` module.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrFile {
    pub structs: Vec<StructDecl>,
    pub enums: Vec<EnumDecl>,
    pub components: Vec<IrComponent>,
}

/// Lowered component declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrComponent {
    pub name: String,
    pub exported: bool,
    pub props: Vec<PropertyDecl>,
    pub root: Option<IrNode>,
}

/// Lowered widget/control-flow node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IrNode {
    Element {
        widget: String,
        canonical_widget: String,
        props: Vec<(String, Expr)>,
        children: Vec<IrNode>,
    },
    Conditional {
        condition: Expr,
        then_node: Box<IrNode>,
        else_node: Option<Box<IrNode>>,
    },
    ForLoop {
        item_var: String,
        index_var: Option<String>,
        iterable: Expr,
        key: Option<Expr>,
        body: Box<IrNode>,
    },
    ChildrenSlot,
}

/// Lower Material 3 sugar aliases to canonical widget kinds so AOT and interpreter match identically.
pub fn canonical_widget_name(name: &str) -> &str {
    match name {
        "ElevatedCard" | "FilledCard" | "OutlinedCard" => "Card",
        "FilledButton" | "TonalButton" | "OutlinedButton" | "TextButton" => "Button",
        "VStack" | "Column" => "Column",
        "HStack" | "Row" => "Row",
        "ZStack" | "Stack" => "Stack",
        other => other,
    }
}

fn lower_element(el: &ElementNode) -> IrNode {
    let props = el
        .props
        .iter()
        .map(|p| (p.name.clone(), p.value.clone()))
        .collect();
    let children = el.children.iter().map(lower_child).collect();
    IrNode::Element {
        widget: el.kind.clone(),
        canonical_widget: canonical_widget_name(&el.kind).to_string(),
        props,
        children,
    }
}

fn lower_child(child: &ChildItem) -> IrNode {
    match child {
        ChildItem::Element(el) => lower_element(el),
        ChildItem::If {
            condition,
            then_branch,
            else_branch,
            ..
        } => IrNode::Conditional {
            condition: condition.clone(),
            then_node: Box::new(lower_element(then_branch)),
            else_node: else_branch.as_deref().map(|b| Box::new(lower_element(b))),
        },
        ChildItem::For {
            item_var,
            index_var,
            iterable,
            key,
            body,
            ..
        } => IrNode::ForLoop {
            item_var: item_var.clone(),
            index_var: index_var.clone(),
            iterable: iterable.clone(),
            key: key.clone(),
            body: Box::new(lower_element(body)),
        },
        ChildItem::ChildrenSlot { .. } => IrNode::ChildrenSlot,
    }
}

fn lower_component(comp: &ComponentDecl) -> IrComponent {
    IrComponent {
        name: comp.name.clone(),
        exported: comp.exported,
        props: comp.properties.clone(),
        root: comp.root.as_ref().map(lower_element),
    }
}

/// Lower a validated [`CuiFile`] AST into canonical [`IrFile`].
pub fn lower_file(file: &CuiFile) -> IrFile {
    IrFile {
        structs: file.structs.clone(),
        enums: file.enums.clone(),
        components: file.components.iter().map(lower_component).collect(),
    }
}
