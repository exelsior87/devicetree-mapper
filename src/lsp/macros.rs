use devicetree_mapper::{Devicetree, NodeId};
use tower_lsp::lsp_types::{Position, Range};

pub enum Lookup {
    Alias(String),
    NodeLabel(String),
    Chosen(String),
    Path(Vec<String>),
}

impl Lookup {
    pub fn resolve(&self, tree: &Devicetree) -> Option<NodeId> {
        match self {
            Self::Alias(name) => tree.node_by_zephyr_alias(name),
            Self::NodeLabel(name) => tree.node_by_zephyr_label(name),
            Self::Chosen(name) => tree.node_by_zephyr_chosen(name),
            Self::Path(components) => tree.node_by_zephyr_path(components),
        }
    }
}

pub fn at_position(source: &str, position: Position) -> Option<(Lookup, Range)> {
    let offset = byte_offset(source, position)?;
    let mut tokens = tokens(source);
    while let Some((start, token)) = tokens.next() {
        if start >= offset {
            break;
        }
        if matches!(token, "DT_ALIAS" | "DT_NODELABEL" | "DT_CHOSEN" | "DT_PATH")
            && let Some((lookup, start, len)) = call_at(token, tokens.clone(), offset)
        {
            let start = position.character - (offset - start) as u32;
            let range = Range::new(
                Position::new(position.line, start),
                Position::new(position.line, start + len as u32),
            );
            return Some((lookup, range));
        }
    }
    None
}

fn call_at<'a>(
    name: &str,
    mut tokens: impl Iterator<Item = (usize, &'a str)>,
    offset: usize,
) -> Option<(Lookup, usize, usize)> {
    if tokens.next()?.1 != "(" {
        return None;
    }

    let mut args = Vec::new();
    let mut hovered = None;
    loop {
        let (start, arg) = tokens.next()?;
        if !arg
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
        {
            return None;
        }
        if (start..start + arg.len()).contains(&offset) {
            hovered = Some((start, arg.len()));
        }
        args.push(arg);
        match tokens.next()?.1 {
            ")" => break,
            "," if name == "DT_PATH" => {}
            _ => return None,
        }
    }

    let (start, len) = hovered?;
    let lookup = match name {
        "DT_ALIAS" => Lookup::Alias(args[0].into()),
        "DT_NODELABEL" => Lookup::NodeLabel(args[0].into()),
        "DT_CHOSEN" => Lookup::Chosen(args[0].into()),
        "DT_PATH" => Lookup::Path(args.into_iter().map(String::from).collect()),
        _ => return None,
    };
    Some((lookup, start, len))
}

fn byte_offset(source: &str, position: Position) -> Option<usize> {
    let mut lines = source.split('\n');
    let mut start = 0;
    for _ in 0..position.line {
        start += lines.next()?.len() + 1;
    }
    let line = lines.next()?.trim_end_matches('\r');
    let mut character = 0;
    for (index, ch) in line.char_indices() {
        if character == position.character {
            return Some(start + index);
        }
        character += ch.len_utf16() as u32;
    }
    (character == position.character).then_some(start + line.len())
}

fn tokens(source: &str) -> impl Iterator<Item = (usize, &str)> + Clone {
    let mut rest = source;
    std::iter::from_fn(move || {
        loop {
            rest = rest.trim_start();
            if let Some(comment) = rest.strip_prefix("//") {
                rest = comment.split_once('\n').map_or("", |(_, tail)| tail);
            } else if let Some(comment) = rest.strip_prefix("/*") {
                rest = comment.split_once("*/").map_or("", |(_, tail)| tail);
            } else {
                break;
            }
        }
        let first = rest.chars().next()?;
        let start = source.len() - rest.len();
        let length = if let Some(raw) = raw_string_length(rest) {
            raw
        } else if matches!(first, '"' | '\'') {
            let mut escaped = false;
            let mut closing = rest.len();
            for (index, ch) in rest.char_indices().skip(1) {
                if !escaped && (ch == first || ch == '\n') {
                    closing = index + ch.len_utf8();
                    break;
                }
                escaped = !escaped && ch == '\\';
            }
            closing
        } else if first == '_' || first.is_alphanumeric() {
            rest.find(|ch: char| ch != '_' && !ch.is_alphanumeric())
                .unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        let (token, tail) = rest.split_at(length);
        rest = tail;
        Some((start, token))
    })
}

fn raw_string_length(source: &str) -> Option<usize> {
    let after_quote = ["R\"", "u8R\"", "uR\"", "UR\"", "LR\""]
        .into_iter()
        .find_map(|prefix| source.strip_prefix(prefix))?;
    let (delimiter, body) = after_quote.split_once('(')?;
    if delimiter.len() > 16
        || !delimiter
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b')' | b'\\'))
    {
        return None;
    }

    let end = format!("){delimiter}\"");
    Some(body.find(&end).map_or(source.len(), |index| {
        source.len() - body.len() + index + end.len()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_zephyr_macro_arguments_to_the_expected_nodes() {
        let tree = Devicetree::parse(
            r#"
            / {
                aliases { status-led = &Blue_LED; };
                chosen {
                    zephyr,console = &uart;
                    zephyr,flash-controller = &{/soc/flash@a0};
                    zephyr,shell-uart = "/soc/serial@F00";
                };
                leds { Blue_LED: led_1 {}; };
                other { led_1 {}; };
                soc {
                    uart: serial@F00 {};
                    flash@a0 {};
                    bus@0,123 { dev.v1 {}; };
                };
            };
        "#,
        )
        .unwrap();

        for (marked_source, expected) in [
            ("DT_ALIAS(|status_led)", "/leds/led_1"),
            ("DT_NODELABEL(|blue_led)", "/leds/led_1"),
            ("DT_CHOSEN(|zephyr_console)", "/soc/serial@F00"),
            ("DT_CHOSEN(|zephyr_flash_controller)", "/soc/flash@a0"),
            ("DT_CHOSEN(|zephyr_shell_uart)", "/soc/serial@F00"),
            ("DT_PATH(|leds, led_1)", "/leds/led_1"),
            ("DT_PATH(other,\n    |led_1)", "/other/led_1"),
            (
                "DT_PATH(soc, /* bus */ bus_0_123, |dev_v1)",
                "/soc/bus@0,123/dev.v1",
            ),
            (
                "DT_PROP(DT_PATH(soc, |serial_f00), status)",
                "/soc/serial@F00",
            ),
        ] {
            let (source, position) = marked_position(marked_source);
            let (lookup, range) = at_position(&source, position).unwrap();
            assert_eq!(range.start, position);
            let id = lookup.resolve(&tree).unwrap();
            assert_eq!(tree.path(id).as_deref(), Some(expected));
        }
    }

    #[test]
    fn returns_no_hover_for_invalid_calls_or_non_arguments() {
        for marked_source in [
            "/* DT_PATH(soc, |uart) */",
            "\"DT_NODELABEL(|gpio)\"",
            "DT_CHOSEN(|zephyr_console, unexpected)",
            "DT_PATH(soc, |uart,)",
            "DT_PATH(soc, |uart",
            "DT_PATH(soc, |, uart)",
            "DT_PATH(|soc-uart)",
            "|DT_PATH(soc)",
        ] {
            let (source, position) = marked_position(marked_source);
            assert!(at_position(&source, position).is_none(), "{marked_source}");
        }
    }

    fn marked_position(source: &str) -> (String, Position) {
        let (before, after) = source.split_once('|').unwrap();
        let line = before.bytes().filter(|&byte| byte == b'\n').count() as u32;
        let column = before.rsplit('\n').next().unwrap().encode_utf16().count() as u32;
        (format!("{before}{after}"), Position::new(line, column))
    }
}
