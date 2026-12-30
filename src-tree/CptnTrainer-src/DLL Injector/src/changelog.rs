//! Changelog parsing and display data for the loader Changelog tab.
//! Source of truth: CHANGELOG.md (embedded at build time).

#![allow(dead_code)]

pub const EMBEDDED: &str = include_str!(concat!(env!("OUT_DIR"), "/CHANGELOG.md"));

#[derive(Clone, Debug, Default)]
pub struct Section {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub fixed: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub tag: String,
    pub date: String,
    pub sections: Section,
}

pub fn parse(md: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut cur: Option<Entry> = None;
    let mut bucket: Option<&'static str> = None;

    let flush = |cur: &mut Option<Entry>, out: &mut Vec<Entry>| {
        if let Some(e) = cur.take() {
            out.push(e);
        }
    };

    for line in md.lines() {
        let line = line.trim_end();
        if let Some(rest) = line.strip_prefix("## ") {
            flush(&mut cur, &mut out);
            bucket = None;
            let rest = rest.trim();
            let (tag, date) = if let Some((t, d)) = rest.split_once(" — ") {
                (t.trim().to_owned(), d.trim().to_owned())
            } else if let Some((t, d)) = rest.split_once(" - ") {
                (t.trim().to_owned(), d.trim().to_owned())
            } else {
                (rest.to_owned(), String::new())
            };
            cur = Some(Entry { tag, date, sections: Section::default() });
            continue;
        }
        if cur.is_none() {
            continue;
        }
        if let Some(h) = line.strip_prefix("### ") {
            bucket = match h.trim().to_ascii_lowercase().as_str() {
                "added" => Some("added"),
                "changed" => Some("changed"),
                "fixed" => Some("fixed"),
                "removed" => Some("removed"),
                _ => None,
            };
            continue;
        }
        if let Some(item) = line.strip_prefix("- ") {
            let item = clean_item(item.trim());
            if item.is_empty() { continue; }
            if let Some(e) = cur.as_mut() {
                match bucket {
                    Some("added") => e.sections.added.push(item),
                    Some("changed") => e.sections.changed.push(item),
                    Some("fixed") => e.sections.fixed.push(item),
                    Some("removed") => e.sections.removed.push(item),
                    Some(_) | None => e.sections.changed.push(item),
                }
            }
        }
    }
    flush(&mut cur, &mut out);
    out
}

pub fn embedded_entries() -> Vec<Entry> {
    parse(EMBEDDED)
}

/// Flatten an entry into display lines: ("header"|"item"|"blank", text)

fn clean_item(s: &str) -> String {
    s.replace("**", "").replace("*", "").replace(char::from(96), "").to_owned()
}

fn wrap_chars(text: &str, width: usize) -> Vec<String> {
    if width == 0 { return vec![text.to_owned()]; }
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if line.is_empty() {
            line.push_str(word);
            continue;
        }
        if line.chars().count() + 1 + word.chars().count() <= width {
            line.push(' ');
            line.push_str(word);
        } else {
            out.push(std::mem::take(&mut line));
            line.push_str(word);
        }
    }
    if !line.is_empty() { out.push(line); }
    if out.is_empty() { out.push(String::new()); }
    out
}

pub fn display_lines(entries: &[Entry]) -> Vec<(LineKind, String)> {
    let mut lines = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            lines.push((LineKind::Blank, String::new()));
        }
        let title = if e.date.is_empty() {
            e.tag.clone()
        } else {
            format!("{}  ·  {}", e.tag, e.date)
        };
        lines.push((LineKind::Version, title));
        for (name, items) in [
            ("Added", &e.sections.added),
            ("Changed", &e.sections.changed),
            ("Fixed", &e.sections.fixed),
            ("Removed", &e.sections.removed),
        ] {
            if items.is_empty() { continue; }
            lines.push((LineKind::Section, name.to_owned()));
            for it in items {
                for (wi, part) in wrap_chars(it, 104).into_iter().enumerate() {
                    let text = if wi == 0 { part } else { format!("  {}", part) };
                    lines.push((LineKind::Item, text));
                }
            }
        }
    }
    lines
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Version,
    Section,
    Item,
    Blank,
}

/// Short notes for the update banner / confirm box (first few bullets).
pub fn summary_text(entry: &Entry, max_lines: usize) -> String {
    let mut bullets = Vec::new();
    for list in [&entry.sections.added, &entry.sections.changed, &entry.sections.fixed, &entry.sections.removed] {
        for it in list {
            bullets.push(format!("• {it}"));
            if bullets.len() >= max_lines { break; }
        }
        if bullets.len() >= max_lines { break; }
    }
    bullets.join("\n")
}

/// Parse a release body or manifest notes field into an Entry for tag.
pub fn from_release_notes(tag: &str, body: &str) -> Entry {
    let mut parsed = parse(&format!("## {tag}\n\n{body}"));
    if let Some(e) = parsed.pop() {
        return e;
    }
    // Plain bullets / paragraphs
    let mut sections = Section::default();
    for line in body.lines() {
        let l = line.trim();
        if l.is_empty() { continue; }
        if let Some(h) = l.strip_prefix("### ") {
            // handled by parse normally; fall through
            let _ = h;
        }
        let item = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).or_else(|| l.strip_prefix("• ")).unwrap_or(l);
        sections.changed.push(clean_item(item));
    }
    Entry { tag: tag.to_owned(), date: String::new(), sections }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections() {
        let md = r#"# Changelog
## v0.02 — 2026-12-30
### Added
- New thing
### Fixed
- Bug
## v0.01 — 2026-12-30
### Added
- First
"#;
        let e = parse(md);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].tag, "v0.02");
        assert_eq!(e[0].sections.added, vec!["New thing".to_owned()]);
        assert_eq!(e[0].sections.fixed, vec!["Bug".to_owned()]);
        assert_eq!(e[1].sections.added[0], "First");
    }
}
