pub mod metrics;
pub mod placeholders;

pub use metrics::{
    BadWordHit, ConflictItem, GenreMatch, GongwenMetricsReport, MetricRow, SectionWeight,
    analyze_gongwen, format_metrics_report, supported_genres,
};
pub use placeholders::{PlaceholderItem, PlaceholderKind, scan_placeholders};

use odoc_model::{ODoc, odoc_to_markdown};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warn,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub severity: Severity,
    pub message: String,
    pub suggestion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// Unified, non-blocking checkup report combining deterministic typos/format hints,
/// placeholder slots, and `lieflat-gongwen` quantitative style metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct CheckupReport {
    pub char_count: u32,
    pub placeholders: Vec<PlaceholderItem>,
    pub findings: Vec<Finding>,
    pub metrics: Option<GongwenMetricsReport>,
    pub hard_conflict_count: u32,
}

/// High-frequency official-document typos with their corrections.
const TYPO_PAIRS: &[(&str, &str)] = &[
    ("布署", "部署"),
    ("部暑", "部署"),
    ("再接再励", "再接再厉"),
    ("一如继往", "一如既往"),
    ("幅射", "辐射"),
    ("帐蓬", "帐篷"),
    ("松驰", "松弛"),
    ("亲睐", "青睐"),
    ("编篡", "编纂"),
    ("急待", "亟待"),
    ("划拔", "划拨"),
    ("迫不急待", "迫不及待"),
    ("穿流不息", "川流不息"),
    ("名符其实", "名副其实"),
    ("相辅相承", "相辅相成"),
];

static WENHAO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^.+〔\d{4}〕\d+号$").expect("wenhao regex"));
static CN_DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[一二两三四五六七八九十〇零]+年[一二三四五六七八九十〇零]+月(?:[一二三四五六七八九十]+日)?")
        .expect("cn date regex")
});

/// Runs a fast, zero-dependency checkup on an `ODoc` without blocking export.
pub fn checkup_document(document: &ODoc, declared_genre: Option<&str>) -> CheckupReport {
    let markdown = odoc_to_markdown(document);
    let mut report = checkup_markdown(&document.body.title.text, &markdown, declared_genre);

    if let Some(number) = document
        .header
        .as_ref()
        .and_then(|header| header.document_number.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        && !WENHAO_RE.is_match(number)
    {
        report.findings.push(Finding {
            id: "FMT-WENHAO".to_owned(),
            severity: Severity::Warn,
            message: format!("发文字号“{number}”建议使用六角括号〔〕，如：云应急〔2026〕27号。"),
            suggestion: Some("使用六角括号〔年份〕序号号".to_owned()),
            token: Some(number.to_owned()),
        });
    }

    report
}

/// Runs a fast checkup directly on raw Markdown/plain-text draft content.
pub fn checkup_markdown(
    title: &str,
    markdown: &str,
    declared_genre: Option<&str>,
) -> CheckupReport {
    let combined = if title.trim().is_empty() {
        markdown.to_owned()
    } else {
        format!("{}\n\n{markdown}", title.trim())
    };
    let placeholders = scan_placeholders(&combined);
    let mut findings = Vec::new();
    apply_typo_rules(&combined, &mut findings);
    apply_chinese_date_rule(&combined, &mut findings);

    let metrics = analyze_gongwen(markdown, declared_genre);
    let char_count = metrics.as_ref().map_or_else(
        || {
            u32::try_from(markdown.chars().filter(|ch| !ch.is_whitespace()).count())
                .unwrap_or(u32::MAX)
        },
        |m| m.char_count,
    );
    let hard_conflict_count = metrics.as_ref().map_or(0, |m| {
        u32::try_from(m.hard_conflicts.len()).unwrap_or(u32::MAX)
    });

    CheckupReport {
        char_count,
        placeholders,
        findings,
        metrics,
        hard_conflict_count,
    }
}

pub fn typescript_bindings() -> String {
    let declarations = [
        Severity::decl(),
        Finding::decl(),
        PlaceholderKind::decl(),
        PlaceholderItem::decl(),
        ConflictItem::decl(),
        MetricRow::decl(),
        SectionWeight::decl(),
        GenreMatch::decl(),
        BadWordHit::decl(),
        GongwenMetricsReport::decl(),
        CheckupReport::decl(),
    ];
    format!(
        "// This file is generated from src-tauri/crates/odoc-lint. Do not edit by hand.\n\nexport {}\n",
        declarations.join("\n\nexport ")
    )
}

fn apply_typo_rules(text: &str, findings: &mut Vec<Finding>) {
    let mut count = 0_u32;
    for (wrong, right) in TYPO_PAIRS {
        if text.contains(wrong) {
            count += 1;
            findings.push(Finding {
                id: format!("SPL-{count:03}"),
                severity: Severity::Warn,
                message: format!("疑似错别字“{wrong}”，建议改为“{right}”。"),
                suggestion: Some((*right).to_owned()),
                token: Some((*wrong).to_owned()),
            });
        }
    }
}

fn apply_chinese_date_rule(text: &str, findings: &mut Vec<Finding>) {
    let mut count = 0_u32;
    for found in CN_DATE_RE.find_iter(text) {
        let matched = found.as_str();
        let converted = chinese_to_digits(matched);
        count += 1;
        findings.push(Finding {
            id: format!("DATE-{count:03}"),
            severity: Severity::Info,
            message: format!("中文数字日期“{matched}”建议按公文规范改用阿拉伯数字：{converted}。"),
            suggestion: Some(converted),
            token: Some(matched.to_owned()),
        });
    }
}

fn chinese_to_digits(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            '〇' | '零' => '0',
            '一' => '1',
            '二' | '两' => '2',
            '三' => '3',
            '四' => '4',
            '五' => '5',
            '六' => '6',
            '七' => '7',
            '八' => '8',
            '九' => '9',
            _ => character,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_hard_conflicts_and_placeholders_accurately() {
        let short_with_h1 = "一、基本情况\n\n二、主要做法\n\n今年以来我镇新增点位【待补：数量】个，再接再励推进整改。";
        let report = checkup_markdown("某镇工作做法", short_with_h1, Some("短经验材料"));
        assert_eq!(report.placeholders.len(), 1);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.token.as_deref() == Some("再接再励"))
        );
        let metrics = report.metrics.expect("metrics should exist");
        assert!(metrics.hard_conflicts.iter().any(|c| c.key == "h1"));
        assert!(metrics.hard_conflicts.iter().any(|c| c.key == "chars"));
    }

    #[test]
    fn statutory_genre_reports_friendly_note_without_hard_conflicts() {
        let notice = "各乡镇人民政府：\n\n现将防汛检查有关事项通知如下：\n\n一、检查时间\n\n于【待补：日期】开展检查。特此通知。";
        let report = checkup_markdown("关于开展防汛检查的通知", notice, Some("通知"));
        let metrics = report.metrics.expect("metrics");
        assert!(metrics.is_statutory);
        assert_eq!(metrics.hard_conflicts.len(), 0);
        assert_eq!(report.placeholders.len(), 1);
    }
}
