//! Deterministic lossless `.cui` source formatter (`GAP-DSL-04`).
//!
//! Preserves comments and blank lines while normalizing indentation and block braces.

/// Formatting configuration for `.cui` files (`[format]` in `craftui.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatConfig {
    pub indent_width: usize,
    pub line_width: usize,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self {
            indent_width: 4,
            line_width: 100,
        }
    }
}

/// Format `.cui` source code deterministically and idempotently while preserving comments.
pub fn format_cui_source(source: &str, config: &FormatConfig) -> String {
    let indent_unit = " ".repeat(config.indent_width.max(2));
    let mut out = String::with_capacity(source.len() + 32);
    let mut depth: usize = 0;
    let mut prev_blank = false;

    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !prev_blank && !out.is_empty() {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;

        let starts_closing = trimmed.starts_with('}') || trimmed.starts_with(']');
        if starts_closing {
            depth = depth.saturating_sub(1);
        }

        for _ in 0..depth {
            out.push_str(&indent_unit);
        }
        out.push_str(trimmed);
        out.push('\n');

        // Count braces outside string literals and line comments.
        let mut opens = 0usize;
        let mut closes = 0usize;
        let mut in_str = false;
        let mut escaped = false;
        let mut chars = trimmed.chars().peekable();
        while let Some(c) = chars.next() {
            if in_str {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_str = false;
                }
                continue;
            }
            if c == '/' && chars.peek() == Some(&'/') {
                break;
            }
            match c {
                '"' => in_str = true,
                '{' => opens += 1,
                '}' => closes += 1,
                _ => {}
            }
        }
        if starts_closing {
            // Leading closing brace was already subtracted above.
            closes = closes.saturating_sub(1);
        }
        depth = depth.saturating_add(opens).saturating_sub(closes);
    }

    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatter_is_idempotent_and_preserves_comments() {
        let messy =
            "export component App {\n  // header comment\nText {\n     text: \"Hi\";\n}\n}\n";
        let cfg = FormatConfig::default();
        let once = format_cui_source(messy, &cfg);
        let twice = format_cui_source(&once, &cfg);
        assert_eq!(once, twice);
        assert!(once.contains("// header comment"));
        assert!(once.contains("    Text {"));
        assert!(once.contains("        text: \"Hi\";"));
    }
}
