use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum PlaceholderKind {
    /// `【待补：...】`
    MissingFact,
    /// `【示意·待核...】`
    Illustrative,
    /// `【待核对原文...】`
    VerifyQuote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct PlaceholderItem {
    pub kind: PlaceholderKind,
    pub raw: String,
    pub label: String,
    pub line: u32,
    pub start_char: u32,
    pub end_char: u32,
}

static PLACEHOLDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"【(待补[：:][^】]*|示意[·・]待核[^】]*|待核对原文[^】]*)】")
        .expect("placeholder regex compiles")
});

/// Scans text for the three canonical `lieflat-gongwen` / Bingbi placeholder markers.
pub fn scan_placeholders(text: &str) -> Vec<PlaceholderItem> {
    let mut items = Vec::new();
    let mut char_offset = 0_usize;

    for (line_idx, line) in text.split('\n').enumerate() {
        for matched in PLACEHOLDER_RE.find_iter(line) {
            let raw = matched.as_str().to_owned();
            let inner = raw
                .trim_start_matches('【')
                .trim_end_matches('】')
                .to_owned();
            let (kind, label) = if let Some(rest) = inner
                .strip_prefix("待补：")
                .or_else(|| inner.strip_prefix("待补:"))
            {
                (PlaceholderKind::MissingFact, rest.trim().to_owned())
            } else if inner.starts_with("示意") {
                (PlaceholderKind::Illustrative, inner)
            } else {
                (PlaceholderKind::VerifyQuote, inner)
            };
            let prefix_chars = line[..matched.start()].chars().count();
            let token_chars = matched.as_str().chars().count();
            let start_char = char_offset + prefix_chars;
            let end_char = start_char + token_chars;
            items.push(PlaceholderItem {
                kind,
                raw,
                label,
                line: u32::try_from(line_idx + 1).unwrap_or(u32::MAX),
                start_char: u32::try_from(start_char).unwrap_or(u32::MAX),
                end_char: u32::try_from(end_char).unwrap_or(u32::MAX),
            });
        }
        char_offset += line.chars().count() + 1;
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_all_three_placeholder_categories() {
        let text =
            "新增充电桩【待补：数量】个，覆盖【示意·待核：约60%】小区，落实【待核对原文】要求。";
        let items = scan_placeholders(text);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].kind, PlaceholderKind::MissingFact);
        assert_eq!(items[0].label, "数量");
        assert_eq!(items[1].kind, PlaceholderKind::Illustrative);
        assert_eq!(items[2].kind, PlaceholderKind::VerifyQuote);
    }
}
