//! Agent messages as markdown: headings, lists, quotes, code blocks, rules and
//! inline bold / italic / `code` / links.
use crate::theme::zpx;

use crate::theme::EggspireTheme;
use crate::views::kit::line;
use gpui_kit::{
    Div, FontStyle, FontWeight, HighlightStyle, IntoElement, ParentElement, Styled, StyledText,
    UnderlineStyle, div,
};
use std::ops::Range;

fn inline(src: &str, theme: &EggspireTheme) -> StyledText {
    let mut text = String::with_capacity(src.len());
    let mut spans: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut rest = src;
    while let Some(ch) = rest.chars().next() {
        let marker = if rest.starts_with("**") {
            Some("**")
        } else if rest.starts_with('`') {
            Some("`")
        } else if rest.starts_with('*') && !rest[1..].starts_with(char::is_whitespace) {
            Some("*")
        } else {
            None
        };
        if let Some(m) = marker {
            let after = &rest[m.len()..];
            if let Some(end) = after.find(m).filter(|e| *e > 0 && !after[..*e].contains('\n')) {
                let inner = &after[..end];
                let start = text.len();
                text.push_str(inner);
                let style = match m {
                    "**" => HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() },
                    "*" => HighlightStyle { font_style: Some(FontStyle::Italic), ..Default::default() },
                    _ => HighlightStyle { background_color: Some(theme.tile_bg), ..Default::default() },
                };
                spans.push((start..text.len(), style));
                rest = &after[end + m.len()..];
                continue;
            }
        }
        if ch == '[' {
            if let Some(close) = rest.find("](") {
                if let Some(end) = rest[close..].find(')') {
                    let label = &rest[1..close];
                    if !label.is_empty() && !label.contains('\n') {
                        let start = text.len();
                        text.push_str(label);
                        spans.push((
                            start..text.len(),
                            HighlightStyle {
                                underline: Some(UnderlineStyle {
                                    thickness: zpx(1.0),
                                    color: Some(theme.text_secondary),
                                    wavy: false,
                                }),
                                ..Default::default()
                            },
                        ));
                        rest = &rest[close + end + 1..];
                        continue;
                    }
                }
            }
        }
        text.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    StyledText::new(text).with_highlights(spans)
}

fn list_marker(trimmed: &str) -> Option<(String, &str)> {
    for b in ["- ", "* ", "+ "] {
        if let Some(r) = trimmed.strip_prefix(b) {
            return Some(("\u{2022}".to_string(), r));
        }
    }
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && digits <= 3 {
        let after = &trimmed[digits..];
        if let Some(r) = after.strip_prefix(". ").or_else(|| after.strip_prefix(") ")) {
            return Some((format!("{}.", &trimmed[..digits]), r));
        }
    }
    None
}

pub fn md_blocks(theme: &EggspireTheme, src: &str) -> Div {
    let mut out = div().flex().flex_col().gap(zpx(10.0));
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i];
        let t = raw.trim_start();
        if t.starts_with("```") {
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            i += 1;
            out = out.child(
                div()
                    .p(zpx(12.0))
                    .rounded(zpx(10.0))
                    .bg(theme.tile_bg)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .text_size(zpx(13.0))
                    .line_height(zpx(20.0))
                    .font_family("monospace")
                    .text_color(theme.text)
                    .child(code.join("\n")),
            );
            continue;
        }
        if t.is_empty() {
            i += 1;
            continue;
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            let size = match hashes {
                1 => 22.0,
                2 => 19.0,
                _ => 17.0,
            };
            out = out.child(
                div()
                    .pt(zpx(4.0))
                    .text_size(zpx(size))
                    .line_height(zpx(size * 1.4))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(inline(t[hashes + 1..].trim(), theme)),
            );
            i += 1;
            continue;
        }
        if t.starts_with("---") && t.chars().all(|c| c == '-') {
            out = out.child(div().h(zpx(1.0)).bg(theme.border));
            i += 1;
            continue;
        }
        if let Some((marker, body)) = list_marker(t) {
            let indent = (raw.len() - t.len()) as f32 / 2.0 * 18.0;
            out = out.child(
                div()
                    .flex()
                    .flex_row()
                    .gap(zpx(8.0))
                    .ml(zpx(indent))
                    .child(line(marker).flex_shrink_0().w(zpx(22.0)).text_color(theme.text_tertiary))
                    .child(div().flex_1().min_w(zpx(0.0)).child(inline(body, theme))),
            );
            i += 1;
            continue;
        }
        if let Some(q) = t.strip_prefix('>') {
            let mut quote = vec![q.trim_start()];
            i += 1;
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                quote.push(lines[i].trim_start()[1..].trim_start());
                i += 1;
            }
            out = out.child(
                div()
                    .pl(zpx(14.0))
                    .border_l_2()
                    .border_color(theme.border_strong)
                    .text_color(theme.text_secondary)
                    .child(inline(&quote.join("\n"), theme)),
            );
            continue;
        }
        let mut para = vec![t];
        i += 1;
        while i < lines.len() {
            let n = lines[i].trim_start();
            if n.is_empty()
                || n.starts_with("```")
                || n.starts_with('#')
                || n.starts_with('>')
                || list_marker(n).is_some()
            {
                break;
            }
            para.push(n);
            i += 1;
        }
        out = out.child(inline(&para.join("\n"), theme));
    }
    out
}
