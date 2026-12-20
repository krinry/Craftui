use craftui_dsl::{canonical_widget_name, generate_rust, lower_file, parse};

#[test]
fn tagged_union_enum_parses_lowers_and_generates_rust() {
    let src = r#"
export enum LoadState {
    Idle,
    Loading,
    Loaded(string),
    Failed(int, string),
}

export component StatusView {
    Text {
        text: "Ready";
    }
}
"#;
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        parsed.diagnostics
    );
    assert_eq!(parsed.file.enums.len(), 1);
    let en = &parsed.file.enums[0];
    assert_eq!(en.tagged_variants.len(), 4);
    assert!(en.tagged_variants[0].fields.is_empty());
    assert_eq!(en.tagged_variants[2].fields.len(), 1);
    assert_eq!(en.tagged_variants[3].fields.len(), 2);

    let ir = lower_file(&parsed.file);
    assert_eq!(ir.enums.len(), 1);
    assert_eq!(ir.components.len(), 1);

    let rust = generate_rust(&parsed.file);
    assert!(rust.contains("pub enum LoadState"));
    assert!(rust.contains("Loaded(String)"));
    assert!(rust.contains("Failed(i32, String)"));
    assert!(!rust.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum LoadState"));
}

#[test]
fn ir_lowering_canonicalizes_material3_aliases() {
    let src = r#"
export component Dashboard {
    VStack {
        ElevatedCard {
            FilledButton {
                text: "Save";
            }
        }
    }
}
"#;
    let parsed = parse(src);
    let ir = lower_file(&parsed.file);
    let root = ir.components[0].root.as_ref().expect("component root");
    match root {
        craftui_dsl::IrNode::Element {
            widget,
            canonical_widget,
            children,
            ..
        } => {
            assert_eq!(widget, "VStack");
            assert_eq!(canonical_widget, "Column");
            if let craftui_dsl::IrNode::Element {
                canonical_widget: card_cw,
                children: card_children,
                ..
            } = &children[0]
            {
                assert_eq!(card_cw, "Card");
                if let craftui_dsl::IrNode::Element {
                    canonical_widget: btn_cw,
                    ..
                } = &card_children[0]
                {
                    assert_eq!(btn_cw, "Button");
                }
            }
        }
        other => panic!("expected Element, got {other:?}"),
    }
    assert_eq!(canonical_widget_name("OutlinedCard"), "Card");
    assert_eq!(canonical_widget_name("HStack"), "Row");
}
