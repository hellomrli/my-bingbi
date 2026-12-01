use crate::{Block, HeadingLevel, ODoc, TableCell, TableRow};
use uuid::Uuid;

fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", Uuid::new_v4())
}

/// Parses a plain-text or Markdown official-document body into `ODoc` blocks.
///
/// Standalone headings (`一、`, `（一）`, `1.`, `（1）`, or Markdown `#`/`##`/`###`) become
/// structured `Block::Heading` nodes so GB/T 9704 export applies the right fonts and numbering,
/// while long inline-numbered paragraphs (common in `lieflat-gongwen` styles like
/// `（一）少数龙头企业……。……`) stay intact as body paragraphs.
#[allow(clippy::too_many_lines)]
pub fn parse_markdown_blocks(markdown: &str) -> (Option<String>, Vec<Block>) {
    let mut extracted_title: Option<String> = None;
    let mut blocks: Vec<Block> = Vec::new();
    let mut paragraph_lines: Vec<String> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();

    let flush_paragraph = |blocks: &mut Vec<Block>, lines: &mut Vec<String>| {
        if lines.is_empty() {
            return;
        }
        let joined = lines.join("").trim().to_owned();
        lines.clear();
        if !joined.is_empty() {
            blocks.push(Block::paragraph(strip_inline_markdown(&joined)));
        }
    };

    let flush_table = |blocks: &mut Vec<Block>, rows: &mut Vec<Vec<String>>| {
        if rows.is_empty() {
            return;
        }
        let table = rows
            .drain(..)
            .map(|cells| TableRow {
                id: new_id("row"),
                cells: cells
                    .into_iter()
                    .map(|content| TableCell {
                        id: new_id("cell"),
                        content: strip_inline_markdown(&content),
                    })
                    .collect(),
            })
            .collect();
        blocks.push(Block::Table {
            id: new_id("table"),
            rows: table,
        });
    };

    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            flush_paragraph(&mut blocks, &mut paragraph_lines);
            flush_table(&mut blocks, &mut table_rows);
            continue;
        }
        if is_horizontal_rule(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph_lines);
            flush_table(&mut blocks, &mut table_rows);
            continue;
        }
        // Markdown table row
        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.matches('|').count() >= 2 {
            flush_paragraph(&mut blocks, &mut paragraph_lines);
            if !is_table_separator(trimmed) {
                let cells = trimmed
                    .trim_matches('|')
                    .split('|')
                    .map(|cell| cell.trim().to_owned())
                    .collect::<Vec<_>>();
                if !cells.is_empty() {
                    table_rows.push(cells);
                }
            }
            continue;
        }
        flush_table(&mut blocks, &mut table_rows);

        // Explicit title prefix or top-level `# Title` before body starts
        if blocks.is_empty() && paragraph_lines.is_empty() && extracted_title.is_none() {
            if let Some(title) = strip_explicit_title_line(trimmed) {
                extracted_title = Some(strip_inline_markdown(title));
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("# ") {
                let candidate = strip_inline_markdown(rest.trim());
                if !candidate.is_empty() && detect_cn_heading(&candidate).is_none() {
                    extracted_title = Some(candidate);
                    continue;
                }
            }
        }

        // Blockquote
        if let Some(quote) = trimmed.strip_prefix('>') {
            flush_paragraph(&mut blocks, &mut paragraph_lines);
            let text = strip_inline_markdown(quote.trim());
            if !text.is_empty() {
                blocks.push(Block::Quote {
                    id: new_id("quote"),
                    content: text,
                });
            }
            continue;
        }

        // Heading detection (either Markdown heading or standalone Chinese official heading)
        if let Some((level, title)) = parse_heading_line(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph_lines);
            if !title.is_empty() {
                blocks.push(Block::heading(level, title));
            }
            continue;
        }

        paragraph_lines.push(trimmed.to_owned());
    }

    flush_paragraph(&mut blocks, &mut paragraph_lines);
    flush_table(&mut blocks, &mut table_rows);

    if blocks.is_empty() {
        blocks.push(Block::paragraph(String::new()));
    }
    (extracted_title, blocks)
}

/// Applies Markdown text (and optional explicit title) onto an existing `ODoc`, preserving
/// metadata, header, footer, and sign-off fields.
pub fn apply_markdown(document: &mut ODoc, title: Option<&str>, markdown: &str) {
    let (extracted_title, blocks) = parse_markdown_blocks(markdown);
    if let Some(explicit) = title.map(str::trim).filter(|value| !value.is_empty()) {
        explicit.clone_into(&mut document.body.title.text);
    } else if let Some(extracted) = extracted_title {
        document.body.title.text = extracted;
    }
    document.body.blocks = blocks;
}

/// Renders an `ODoc` body back into clean, continuous editable plain text with canonical
/// Chinese heading numbering (`一、`, `（一）`, `1.`, `（1）`).
pub fn odoc_to_markdown(document: &ODoc) -> String {
    let mut l1 = 0_usize;
    let mut l2 = 0_usize;
    let mut l3 = 0_usize;
    let mut l4 = 0_usize;
    let mut parts = Vec::new();

    for block in &document.body.blocks {
        match block {
            Block::Heading { level, content, .. } => {
                let text = content.trim();
                let formatted = match level {
                    HeadingLevel::L1 => {
                        l1 += 1;
                        l2 = 0;
                        l3 = 0;
                        l4 = 0;
                        if starts_with_l1(text) {
                            text.to_owned()
                        } else {
                            format!("{}、{text}", cn_numeral(l1))
                        }
                    }
                    HeadingLevel::L2 => {
                        l2 += 1;
                        l3 = 0;
                        l4 = 0;
                        if starts_with_l2(text) {
                            text.to_owned()
                        } else {
                            format!("（{}）{text}", cn_numeral(l2))
                        }
                    }
                    HeadingLevel::L3 => {
                        l3 += 1;
                        l4 = 0;
                        if starts_with_l3(text) {
                            text.to_owned()
                        } else {
                            format!("{l3}.{text}")
                        }
                    }
                    HeadingLevel::L4 => {
                        l4 += 1;
                        if starts_with_l4(text) {
                            text.to_owned()
                        } else {
                            format!("（{l4}）{text}")
                        }
                    }
                };
                if !formatted.trim().is_empty() {
                    parts.push(formatted);
                }
            }
            Block::Paragraph { content, .. } => {
                let text = content.trim();
                if !text.is_empty() {
                    parts.push(text.to_owned());
                }
            }
            Block::Quote { content, .. } => {
                let text = content.trim();
                if !text.is_empty() {
                    parts.push(format!("> {text}"));
                }
            }
            Block::List { items, .. } => {
                let lines = items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| !item.content.trim().is_empty())
                    .map(|(index, item)| format!("{}. {}", index + 1, item.content.trim()))
                    .collect::<Vec<_>>();
                if !lines.is_empty() {
                    parts.push(lines.join("\n"));
                }
            }
            Block::Table { rows, .. } => {
                let mut lines = Vec::new();
                for (row_idx, row) in rows.iter().enumerate() {
                    let cells = row
                        .cells
                        .iter()
                        .map(|cell| cell.content.trim())
                        .collect::<Vec<_>>();
                    lines.push(format!("| {} |", cells.join(" | ")));
                    if row_idx == 0 {
                        let sep = vec!["---"; cells.len()].join(" | ");
                        lines.push(format!("| {sep} |"));
                    }
                }
                if !lines.is_empty() {
                    parts.push(lines.join("\n"));
                }
            }
        }
    }

    parts.join("\n\n")
}

fn strip_explicit_title_line(line: &str) -> Option<&str> {
    line.strip_prefix("【标题】")
        .or_else(|| line.strip_prefix("标题："))
        .or_else(|| line.strip_prefix("标题:"))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn is_horizontal_rule(line: &str) -> bool {
    line.len() >= 3 && line.chars().all(|ch| ch == '-' || ch == '*' || ch == '_')
}

fn is_table_separator(line: &str) -> bool {
    line.trim_matches('|').split('|').all(|cell| {
        let trimmed = cell.trim();
        !trimmed.is_empty() && trimmed.chars().all(|ch| ch == '-' || ch == ':')
    })
}

fn strip_inline_markdown(text: &str) -> String {
    let mut out = text.replace("**", "").replace("__", "");
    if out.contains('`') {
        out = out.replace('`', "");
    }
    out.trim().to_owned()
}

fn parse_heading_line(line: &str) -> Option<(HeadingLevel, String)> {
    // Markdown heading prefix (`## `, `### `, `#### `)
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    if (2..=5).contains(&hashes) && line[hashes..].starts_with(' ') {
        let clean = strip_inline_markdown(line[hashes..].trim());
        if let Some((cn_level, body)) = detect_cn_heading(&clean) {
            return Some((cn_level, body));
        }
        let level = match hashes {
            2 => HeadingLevel::L1,
            3 => HeadingLevel::L2,
            4 => HeadingLevel::L3,
            _ => HeadingLevel::L4,
        };
        return Some((level, clean));
    }

    let clean = strip_inline_markdown(line);
    detect_cn_heading(&clean)
}

fn detect_cn_heading(line: &str) -> Option<(HeadingLevel, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    // L1: `一、...`
    if let Some(rest) = strip_cn_l1(trimmed) {
        let rest = rest.trim();
        if !rest.is_empty() && is_standalone_heading_body(rest, 60) {
            return Some((HeadingLevel::L1, rest.to_owned()));
        }
        return None;
    }
    // L2: `（一）...`
    if let Some(rest) = strip_cn_l2(trimmed) {
        let rest = rest.trim();
        if !rest.is_empty() && is_standalone_heading_body(rest, 45) {
            return Some((HeadingLevel::L2, rest.to_owned()));
        }
        return None;
    }
    // L3: `1. ...` or `1．...`
    if let Some(rest) = strip_cn_l3(trimmed) {
        let rest = rest.trim();
        if !rest.is_empty() && is_standalone_heading_body(rest, 45) {
            return Some((HeadingLevel::L3, rest.to_owned()));
        }
        return None;
    }
    // L4: `（1）...`
    if let Some(rest) = strip_cn_l4(trimmed) {
        let rest = rest.trim();
        if !rest.is_empty() && is_standalone_heading_body(rest, 40) {
            return Some((HeadingLevel::L4, rest.to_owned()));
        }
    }
    None
}

/// Ensures inline-numbered paragraphs like `（一）标题。紧接着一大段正文……` are kept as body
/// paragraphs rather than turned into headings.
fn is_standalone_heading_body(body: &str, max_chars: usize) -> bool {
    let count = body.chars().count();
    if count > max_chars {
        return false;
    }
    if let Some(period_pos) = body.find('。') {
        let after = body[(period_pos + '。'.len_utf8())..].trim();
        if !after.is_empty() {
            return false;
        }
    }
    true
}

fn is_cn_numeral(ch: char) -> bool {
    matches!(
        ch,
        '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '百'
    )
}

fn strip_cn_l1(text: &str) -> Option<&str> {
    let mut chars = text.char_indices().peekable();
    let mut saw_num = false;
    while let Some(&(_, ch)) = chars.peek() {
        if is_cn_numeral(ch) {
            saw_num = true;
            chars.next();
        } else {
            break;
        }
    }
    if !saw_num {
        return None;
    }
    let &(idx, ch) = chars.peek()?;
    if ch == '、' {
        Some(&text[(idx + '、'.len_utf8())..])
    } else {
        None
    }
}

fn strip_cn_l2(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('（').or_else(|| text.strip_prefix('('))?;
    let close = rest.find('）').or_else(|| rest.find(')'))?;
    let inside = &rest[..close];
    if !inside.is_empty() && inside.chars().all(is_cn_numeral) {
        let close_len = rest[close..].chars().next().map_or(1, char::len_utf8);
        Some(&rest[(close + close_len)..])
    } else {
        None
    }
}

fn strip_cn_l3(text: &str) -> Option<&str> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return None;
    }
    let after = &text[digits..];
    let rest = after
        .strip_prefix('.')
        .or_else(|| after.strip_prefix('．'))?;
    let first = rest.trim_start().chars().next()?;
    if first.is_ascii_digit() {
        return None;
    }
    Some(rest)
}

fn strip_cn_l4(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('（').or_else(|| text.strip_prefix('('))?;
    let close = rest.find('）').or_else(|| rest.find(')'))?;
    let inside = &rest[..close];
    if !inside.is_empty() && inside.len() <= 3 && inside.bytes().all(|b| b.is_ascii_digit()) {
        let close_len = rest[close..].chars().next().map_or(1, char::len_utf8);
        Some(&rest[(close + close_len)..])
    } else {
        None
    }
}

fn starts_with_l1(text: &str) -> bool {
    strip_cn_l1(text).is_some()
}

fn starts_with_l2(text: &str) -> bool {
    strip_cn_l2(text).is_some()
}

fn starts_with_l3(text: &str) -> bool {
    strip_cn_l3(text).is_some()
}

fn starts_with_l4(text: &str) -> bool {
    strip_cn_l4(text).is_some()
}

fn cn_numeral(value: usize) -> String {
    const DIGITS: [&str; 10] = ["", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    match value {
        0 => "零".to_owned(),
        1..=9 => DIGITS[value].to_owned(),
        10 => "十".to_owned(),
        11..=19 => format!("十{}", DIGITS[value - 10]),
        20..=99 => format!("{}{}{}", DIGITS[value / 10], "十", DIGITS[value % 10]),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_inline_paragraphs_and_round_trips_to_markdown() {
        let sample = "# 关于开展电动自行车充停设施补建的工作方案\n\n\
为深入落实上级部署，制定本方案。\n\n\
**一、工作目标**\n\n\
到今年年底，新增集中充停点位【待补：xx】个。\n\n\
（一）摸清底数，建好台账。\n\n\
1．开展全域拉网式排查。以住宅小区和城中村为重点，逐小区逐楼栋核清电动自行车保有量、现有充电端口数量以及集中停放场所的面积和消防设施配置状况。\n";

        let mut doc = ODoc::empty();
        apply_markdown(&mut doc, None, sample);
        assert_eq!(
            doc.body.title.text,
            "关于开展电动自行车充停设施补建的工作方案"
        );
        assert!(matches!(
            &doc.body.blocks[1],
            Block::Heading {
                level: HeadingLevel::L1,
                content,
                ..
            } if content == "工作目标"
        ));
        assert!(matches!(
            &doc.body.blocks[3],
            Block::Heading {
                level: HeadingLevel::L2,
                content,
                ..
            } if content == "摸清底数，建好台账。"
        ));
        // Long inline-numbered paragraph must remain a Paragraph!
        assert!(matches!(
            &doc.body.blocks[4],
            Block::Paragraph { content, .. } if content.starts_with("1．开展全域拉网式排查。")
        ));

        let rendered = odoc_to_markdown(&doc);
        assert!(rendered.contains("一、工作目标"));
        assert!(rendered.contains("（一）摸清底数，建好台账。"));
        assert!(rendered.contains("1．开展全域拉网式排查。"));
    }
}
