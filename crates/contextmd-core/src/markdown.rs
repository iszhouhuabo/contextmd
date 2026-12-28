//! Small ATX section locator; intentionally not a complete Markdown parser.
//! SPDX-License-Identifier: GPL-3.0-only
#[derive(Debug)]
pub(crate) struct Heading<'a> {
    pub title: &'a str,
    pub level: usize,
    pub line: usize,
    pub byte: usize,
}

fn fence(line: &str) -> Option<(char, usize, &str)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let marker = trimmed.chars().next()?;
    if !matches!(marker, '`' | '~') {
        return None;
    }
    let count = trimmed.chars().take_while(|c| *c == marker).count();
    (count >= 3).then(|| (marker, count, &trimmed[count..]))
}
pub(crate) fn headings(text: &str) -> Vec<Heading<'_>> {
    let mut out = Vec::new();
    let mut offset = 0;
    let mut frontmatter = text.lines().next() == Some("---");
    let mut in_fence: Option<(char, usize)> = None;
    for (i, raw) in text.split_inclusive('\n').enumerate() {
        let byte = offset;
        offset += raw.len();
        let l = raw.trim_end_matches(['\r', '\n']);
        if frontmatter {
            if i > 0 && matches!(l.trim(), "---" | "...") {
                frontmatter = false;
            }
            continue;
        }
        if let Some((marker, count, rest)) = fence(l) {
            if let Some((m, n)) = in_fence {
                if m == marker && count >= n && rest.trim().is_empty() {
                    in_fence = None;
                }
            } else {
                in_fence = Some((marker, count));
            }
            continue;
        }
        if in_fence.is_some() {
            continue;
        }
        let line = l.trim_start_matches(' ');
        if l.len() - line.len() > 3 {
            continue;
        }
        let level = line.bytes().take_while(|b| *b == b'#').count();
        if !(1..=6).contains(&level) || !line[level..].starts_with([' ', '\t']) {
            continue;
        }
        let title = line[level..].trim();
        let without = title.trim_end_matches('#');
        let title = if without.len() != title.len() && without.ends_with([' ', '\t']) {
            without.trim_end()
        } else {
            title
        };
        if !title.is_empty() {
            out.push(Heading {
                title,
                level,
                line: i + 1,
                byte,
            });
        }
    }
    out
}

pub(crate) fn span(text: &str, title: &str) -> crate::Result<(usize, usize, usize)> {
    let headings = headings(text);
    let choices = headings
        .iter()
        .enumerate()
        .filter(|(_, h)| h.title == title)
        .collect::<Vec<_>>();
    match choices.as_slice() {
        [] => Err(crate::Error::NotFound),
        [(i, h)] => {
            let end = headings
                .iter()
                .skip(i + 1)
                .find(|next| next.level <= h.level)
                .map_or(text.len(), |next| next.byte);
            Ok((h.byte, end, h.line))
        }
        _ => Err(crate::Error::AmbiguousSection),
    }
}
