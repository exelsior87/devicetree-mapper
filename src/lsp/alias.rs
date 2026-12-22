use tower_lsp::lsp_types::{Position, Range};

pub fn at_position(source: &str, position: Position) -> Option<(&str, Range)> {
    let offset = byte_offset(source, position)?;
    let mut tokens = tokens(source);
    let mut previous = "";
    let mut before_previous = "";

    while let Some((start, token)) = tokens.next() {
        if start > offset {
            return None;
        }
        if offset < start + token.len() {
            if before_previous != "DT_ALIAS"
                || previous != "("
                || !token.starts_with(|ch: char| ch == '_' || ch.is_ascii_alphabetic())
                || !token
                    .bytes()
                    .all(|ch| ch == b'_' || ch.is_ascii_alphanumeric())
                || tokens.next()?.1 != ")"
            {
                return None;
            }

            let start = position.character - (offset - start) as u32;
            let range = Range::new(
                Position::new(position.line, start),
                Position::new(position.line, start + token.len() as u32),
            );
            return Some((token, range));
        }
        before_previous = previous;
        previous = token;
    }

    None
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

fn tokens(source: &str) -> impl Iterator<Item = (usize, &str)> {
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
