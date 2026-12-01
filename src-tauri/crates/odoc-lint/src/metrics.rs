//! Native Rust implementation of `lieflat-gongwen/scripts/check_params.py`.
//!
//! Principle: only hard conflicts (genre/family mismatch) are flagged as errors; all other
//! corpus quartile ranges (`p25..=p75`) are descriptive reference guides, never rigid gates.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::sync::LazyLock;
use ts_rs::TS;

#[derive(Debug, Clone, Copy)]
struct RangeRef {
    lo: f64,
    hi: f64,
    mid: f64,
}

impl RangeRef {
    const fn new(lo: f64, hi: f64, mid: f64) -> Self {
        Self { lo, hi, mid }
    }
}

#[derive(Debug, Clone, Copy)]
struct GenreRef {
    name: &'static str,
    family: &'static str,
    sample_n: u32,
    id_param: &'static str,
    chars: RangeRef,
    sent: RangeRef,
    h1: RangeRef,
    h2: RangeRef,
    h3: RangeRef,
    yishi: RangeRef,
    dun: RangeRef,
    qz: RangeRef,
    yq: RangeRef,
    jy: RangeRef,
    pct: RangeRef,
    paras: Option<RangeRef>,
    para_len: Option<RangeRef>,
    quote: Option<RangeRef>,
    quote_long: Option<RangeRef>,
    focus: Option<(f64, f64, f64, &'static str)>,
    is_business_h1: bool,
}

const GENRE_REFS: &[GenreRef] = &[
    GenreRef {
        name: "调研报告",
        family: "公文族",
        sample_n: 75,
        id_param: "一是二是分层最密 + 建议词最多（向上级建言）",
        chars: RangeRef::new(3108.0, 3820.0, 3492.0),
        sent: RangeRef::new(45.0, 59.0, 53.0),
        h1: RangeRef::new(3.0, 3.0, 3.0),
        h2: RangeRef::new(0.0, 11.0, 9.0),
        h3: RangeRef::new(0.0, 0.0, 0.0),
        yishi: RangeRef::new(0.0, 12.0, 9.0),
        dun: RangeRef::new(19.0, 26.0, 22.0),
        qz: RangeRef::new(0.0, 2.0, 1.0),
        yq: RangeRef::new(18.0, 31.0, 26.0),
        jy: RangeRef::new(2.0, 5.0, 3.0),
        pct: RangeRef::new(0.0, 1.0, 0.0),
        paras: None,
        para_len: None,
        quote: None,
        quote_long: None,
        focus: Some((35.0, 49.0, 41.0, "各功能段较均衡")),
        is_business_h1: false,
    },
    GenreRef {
        name: "领导讲话",
        family: "公文族",
        sample_n: 44,
        id_param: "要求词密度最高 + 三级标题为 0",
        chars: RangeRef::new(3100.0, 4200.0, 3700.0),
        sent: RangeRef::new(48.0, 64.0, 56.0),
        h1: RangeRef::new(3.0, 3.0, 3.0),
        h2: RangeRef::new(3.0, 9.0, 5.0),
        h3: RangeRef::new(0.0, 0.0, 0.0),
        yishi: RangeRef::new(2.0, 8.0, 5.0),
        dun: RangeRef::new(18.0, 27.0, 21.0),
        qz: RangeRef::new(1.0, 3.0, 2.0),
        yq: RangeRef::new(35.0, 55.0, 45.0),
        jy: RangeRef::new(0.0, 4.0, 2.0),
        pct: RangeRef::new(0.0, 0.0, 0.0),
        paras: None,
        para_len: None,
        quote: None,
        quote_long: None,
        focus: Some((33.0, 41.0, 36.0, "各段近乎等重")),
        is_business_h1: false,
    },
    GenreRef {
        name: "工作意见",
        family: "公文族",
        sample_n: 25,
        id_param: "二级标题最多（约13个）+ 几乎不用\"一是\"",
        chars: RangeRef::new(2900.0, 3800.0, 3300.0),
        sent: RangeRef::new(52.0, 66.0, 58.0),
        h1: RangeRef::new(4.0, 6.0, 5.0),
        h2: RangeRef::new(9.0, 14.0, 13.0),
        h3: RangeRef::new(0.0, 0.0, 0.0),
        yishi: RangeRef::new(0.0, 3.0, 1.0),
        dun: RangeRef::new(25.0, 31.0, 28.0),
        qz: RangeRef::new(1.0, 3.0, 2.0),
        yq: RangeRef::new(30.0, 55.0, 40.0),
        jy: RangeRef::new(0.0, 2.0, 1.0),
        pct: RangeRef::new(0.0, 1.0, 0.0),
        paras: None,
        para_len: None,
        quote: None,
        quote_long: None,
        focus: Some((24.0, 50.0, 42.0, "任务段较重")),
        is_business_h1: true,
    },
    GenreRef {
        name: "经验材料",
        family: "公文族",
        sample_n: 22,
        id_param: "一级标题最少（约2个），靠段落推进",
        chars: RangeRef::new(2900.0, 4600.0, 3600.0),
        sent: RangeRef::new(50.0, 63.0, 56.0),
        h1: RangeRef::new(2.0, 3.0, 2.0),
        h2: RangeRef::new(0.0, 4.0, 2.0),
        h3: RangeRef::new(0.0, 3.0, 1.0),
        yishi: RangeRef::new(2.0, 9.0, 6.0),
        dun: RangeRef::new(14.0, 23.0, 19.0),
        qz: RangeRef::new(0.0, 3.0, 1.0),
        yq: RangeRef::new(12.0, 30.0, 20.0),
        jy: RangeRef::new(1.0, 5.0, 3.0),
        pct: RangeRef::new(0.0, 2.0, 1.0),
        paras: None,
        para_len: None,
        quote: None,
        quote_long: None,
        focus: Some((27.0, 56.0, 33.0, "做法段较重")),
        is_business_h1: false,
    },
    GenreRef {
        name: "工作方案",
        family: "公文族",
        sample_n: 10,
        id_param: "三级标题最多（约11个），唯一大量用\"1.\"的文种",
        chars: RangeRef::new(2700.0, 5000.0, 3600.0),
        sent: RangeRef::new(45.0, 68.0, 55.0),
        h1: RangeRef::new(4.0, 6.0, 5.0),
        h2: RangeRef::new(4.0, 9.0, 8.0),
        h3: RangeRef::new(5.0, 17.0, 11.0),
        yishi: RangeRef::new(0.0, 2.0, 1.0),
        dun: RangeRef::new(14.0, 22.0, 18.0),
        qz: RangeRef::new(1.0, 4.0, 2.0),
        yq: RangeRef::new(14.0, 32.0, 22.0),
        jy: RangeRef::new(3.0, 10.0, 6.0),
        pct: RangeRef::new(0.0, 1.0, 0.0),
        paras: None,
        para_len: None,
        quote: None,
        quote_long: None,
        focus: Some((37.0, 58.0, 46.0, "任务段较重")),
        is_business_h1: true,
    },
    GenreRef {
        name: "经验总结",
        family: "公文族",
        sample_n: 8,
        id_param: "引号概念密度冠军 + 零百分比",
        chars: RangeRef::new(2100.0, 2700.0, 2500.0),
        sent: RangeRef::new(58.0, 71.0, 64.0),
        h1: RangeRef::new(3.0, 4.0, 3.0),
        h2: RangeRef::new(2.0, 6.0, 4.0),
        h3: RangeRef::new(0.0, 0.0, 0.0),
        yishi: RangeRef::new(3.0, 8.0, 5.0),
        dun: RangeRef::new(23.0, 31.0, 27.0),
        qz: RangeRef::new(0.0, 1.0, 0.0),
        yq: RangeRef::new(10.0, 20.0, 14.0),
        jy: RangeRef::new(0.0, 1.0, 0.0),
        pct: RangeRef::new(0.0, 0.0, 0.0),
        paras: None,
        para_len: None,
        quote: None,
        quote_long: None,
        focus: Some((29.0, 42.0, 36.0, "各段近乎等重")),
        is_business_h1: false,
    },
    GenreRef {
        name: "短经验材料",
        family: "党建族",
        sample_n: 77,
        id_param: "零一级标题 + 长引号引语多（引群众原话）",
        chars: RangeRef::new(950.0, 1300.0, 1119.0),
        sent: RangeRef::new(45.0, 57.0, 51.0),
        h1: RangeRef::new(0.0, 0.0, 0.0),
        h2: RangeRef::new(0.0, 1.0, 0.0),
        h3: RangeRef::new(0.0, 0.0, 0.0),
        yishi: RangeRef::new(0.0, 1.0, 1.0),
        dun: RangeRef::new(20.0, 27.0, 24.0),
        qz: RangeRef::new(0.0, 1.0, 0.0),
        yq: RangeRef::new(1.0, 4.0, 3.0),
        jy: RangeRef::new(0.0, 1.0, 0.0),
        pct: RangeRef::new(0.0, 1.0, 0.0),
        paras: Some(RangeRef::new(5.0, 7.0, 6.0)),
        para_len: Some(RangeRef::new(130.0, 185.0, 156.0)),
        quote: Some(RangeRef::new(10.0, 18.0, 14.0)),
        quote_long: Some(RangeRef::new(1.8, 4.0, 2.9)),
        focus: None,
        is_business_h1: false,
    },
];

const STATUTORY_GENRES: &[&str] = &[
    "报告", "通知", "请示", "批复", "函", "决定", "条例", "意见", "通报", "纪要",
];

const BAD_WORDS: &[(&str, &str)] = &[
    ("我觉得", "公文不用第一人称主观判断 → 研究认为/实践表明"),
    ("我认为", "公文不用第一人称主观判断 → 研究认为/实践表明"),
    ("非常", "空洞程度副词 → 用数据或事实替代"),
    ("取得了显著成效", "万能废话 → 说清具体成效"),
    ("希望领导重视", "太直白 → 用论证逻辑自然导向结论"),
    ("问题很多", "缺乏具体性 → 列举具体问题"),
    ("尽快", "模糊时限 → 明确到月/日"),
    ("相关部门", "模糊主体 → 明确牵头和配合单位"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct ConflictItem {
    pub key: String,
    pub actual: String,
    pub message: String,
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct MetricRow {
    pub key: String,
    pub label: String,
    pub actual: f64,
    pub median: f64,
    pub low: f64,
    pub high: f64,
    pub in_range: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SectionWeight {
    pub name: String,
    pub chars: u32,
    pub percent: f64,
    pub is_heaviest: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct GenreMatch {
    pub genre: String,
    pub family: String,
    pub distance: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct BadWordHit {
    pub word: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct GongwenMetricsReport {
    pub genre: String,
    pub family: String,
    pub is_statutory: bool,
    pub statutory_note: Option<String>,
    pub sample_n: u32,
    pub id_param: String,
    pub char_count: u32,
    pub avg_sentence_len: f64,
    pub hard_conflicts: Vec<ConflictItem>,
    pub soft_hints: Vec<ConflictItem>,
    pub metrics: Vec<MetricRow>,
    pub h1_titles: Vec<String>,
    pub h1_avg_len: f64,
    pub h1_target: Option<String>,
    pub section_weights: Vec<SectionWeight>,
    pub focus_summary: Option<String>,
    pub punctuation_notes: Vec<String>,
    pub bad_words: Vec<BadWordHit>,
    pub family_mismatch_warning: Option<String>,
    pub genre_matches: Vec<GenreMatch>,
}

struct Analyzed {
    chars: usize,
    sent: f64,
    h1: usize,
    h1_titles: Vec<String>,
    h2: usize,
    h3: usize,
    yishi: usize,
    dun: f64,
    qz: usize,
    yq: usize,
    jy: usize,
    pct: usize,
    quote: usize,
    quote_long: f64,
    paras: usize,
    para_len: usize,
    ascii_quote: usize,
    dash: usize,
    sections: Vec<(String, usize, f64)>,
    plain: String,
}

static MD_HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#{1,6}\s+").expect("md heading regex"));
static SKIP_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\||-{3,}|>)").expect("skip line regex"));
static SENT_SPLIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[。！？；]").expect("sent split regex"));
static LEVEL_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[一二三四五六七八九十]+、|^（[一二三四五六七八九十]+）|^\d+[．.]")
        .expect("level prefix regex")
});
static H1_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\**([一二三四五六七八九十]+、)([^\n]{2,80})").expect("h1 regex")
});
static H2_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\**（[一二三四五六七八九十]+）").expect("h2 regex"));
static H3_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\**\d+[．.]\s*\D").expect("h3 regex"));
static H1_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\**[一二三四五六七八九十]+、").expect("h1 line regex"));
static YISHI_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[一二三四五六七八九]是[，、]?").expect("yishi regex"));
static QUOTE_STRIP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[“"][^”"]{0,20}[”"]"#).expect("quote strip regex"));
static PLACEHOLDER_STRIP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"【[^】]*】").expect("placeholder strip regex"));
static PCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(?:\.\d+)?%").expect("pct regex"));
static SHORT_QUOTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[“"][^”"]{1,8}[”"]"#).expect("short quote regex"));
static LONG_QUOTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"“[^”]{9,}”").expect("long quote regex"));
static COLON_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([^\n]{0,12})：").expect("colon regex"));
static COLON_LEVEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[一二三四五六七八九十]+、|（[一二三四五六七八九十]）|\d+[．.]")
        .expect("colon level regex")
});
static COLON_QUOTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"说|问|讲|提|指出|反映|回忆|告诉|表示|答").expect("colon quote"));
static COLON_ORG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"人民政府|部门|单位|书记|镇长|同志|负责人").expect("colon org"));
static QUOTE_FULL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"“[^”]*”").expect("quote full regex"));
static META_WORD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"其实[是就]|说到底|归根到底|本质上").expect("meta word regex"));
static H1_GAP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"　{2,}|\s{3,}").expect("h1 gap regex"));

/// Lists supported `lieflat-gongwen` genres.
pub fn supported_genres() -> Vec<(&'static str, &'static str)> {
    GENRE_REFS
        .iter()
        .map(|item| (item.name, item.id_param))
        .collect()
}

/// Evaluates a draft text using the exact `lieflat-gongwen` statistical model.
///
/// If `declared_genre` is `None`, the closest genre by normalized parameter distance is selected.
pub fn analyze_gongwen(text: &str, declared_genre: Option<&str>) -> Option<GongwenMetricsReport> {
    let analyzed = analyze_raw(text)?;
    let matches = match_genres(&analyzed);

    let normalized_genre = declared_genre
        .map(str::trim)
        .filter(|value| !value.is_empty());

    // Handle statutory document types explicitly (same behavior as `check_params.py`).
    if let Some(genre) = normalized_genre
        && STATUTORY_GENRES.contains(&genre)
    {
        return Some(build_statutory_report(&analyzed, genre, matches));
    }

    let genre_ref = normalized_genre
        .and_then(|name| GENRE_REFS.iter().find(|candidate| candidate.name == name))
        .unwrap_or_else(|| {
            let best_name = matches
                .first()
                .map_or("调研报告", |item| item.genre.as_str());
            GENRE_REFS
                .iter()
                .find(|candidate| candidate.name == best_name)
                .unwrap_or(&GENRE_REFS[0])
        });

    Some(build_genre_report(&analyzed, genre_ref, matches))
}

/// Formats a `GongwenMetricsReport` into a clean text report matching `check_params.py` style,
/// ideal for returning to an LLM tool call.
pub fn format_metrics_report(report: &GongwenMetricsReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "文体：{}（{}，语料样本 n={}）",
        report.genre, report.family, report.sample_n
    );
    if !report.id_param.is_empty() {
        let _ = writeln!(out, "身份证参数：{}", report.id_param);
    }
    if let Some(note) = &report.statutory_note {
        let _ = writeln!(out, "说明：{note}");
    }

    if !report.is_statutory {
        let _ = writeln!(out, "\n【硬冲突检查】判文种识别错误，非风格差异");
        if report.hard_conflicts.is_empty() {
            let _ = writeln!(out, "✓ 通过");
        } else {
            for item in &report.hard_conflicts {
                let _ = writeln!(
                    out,
                    "✗ {}（实测 {}={}，依据：{}）",
                    item.message, item.key, item.actual, item.basis
                );
            }
        }
        for hint in &report.soft_hints {
            let _ = writeln!(
                out,
                "⚠ {}（实测 {}={}，{}）",
                hint.message, hint.key, hint.actual, hint.basis
            );
        }

        let _ = writeln!(out, "\n【参数对照】仅供参考，偏离不等于错误");
        for row in &report.metrics {
            let mark = if row.in_range { "✓" } else { "⚠偏离" };
            let _ = writeln!(
                out,
                "- {}：实测 {} ｜ 中位 {} ｜ 常见区间 {}-{}  {}",
                row.label,
                fmt_num(row.actual),
                fmt_num(row.median),
                fmt_num(row.low),
                fmt_num(row.high),
                mark
            );
        }
    }

    if !report.punctuation_notes.is_empty() {
        let _ = writeln!(out, "\n【标点与修辞检查】");
        for note in &report.punctuation_notes {
            let _ = writeln!(out, "⚠ {note}");
        }
    }

    if !report.h1_titles.is_empty() {
        let _ = writeln!(
            out,
            "\n【一级标题】平均 {:.1} 字（目标 {}）",
            report.h1_avg_len,
            report.h1_target.as_deref().unwrap_or("视文种而定")
        );
        for title in report.h1_titles.iter().take(6) {
            let _ = writeln!(out, "  · {title}");
        }
    }

    if let Some(focus) = &report.focus_summary {
        let _ = writeln!(out, "\n【重心分布】{focus}");
        for sec in &report.section_weights {
            let mark = if sec.is_heaviest { " ←最重" } else { "" };
            let _ = writeln!(
                out,
                "  {:>5.1}%  {:>5}字  {}{}",
                sec.percent, sec.chars, sec.name, mark
            );
        }
    }

    if let Some(warn) = &report.family_mismatch_warning {
        let _ = writeln!(out, "\n【文体族提示】⚠ {warn}");
    }

    if !report.bad_words.is_empty() {
        let _ = writeln!(out, "\n【避坑词】");
        for hit in &report.bad_words {
            let _ = writeln!(out, "⚠ \"{}\" — {}", hit.word, hit.reason);
        }
    }

    out
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
fn analyze_raw(text: &str) -> Option<Analyzed> {
    let mut body_lines = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if MD_HEADING_RE.is_match(line) {
            body_lines.push(MD_HEADING_RE.replace(line, "").into_owned());
        } else if !SKIP_LINE_RE.is_match(line) {
            body_lines.push(line.to_owned());
        }
    }
    let body = body_lines.join("\n");
    let plain = body.replace("**", "").replace("__", "").replace('`', "");
    let chars = plain.chars().filter(|ch| *ch != '\n').count();
    if chars == 0 {
        return None;
    }

    let sents: Vec<usize> = SENT_SPLIT_RE
        .split(&plain)
        .filter_map(|segment| {
            let trimmed = segment.trim();
            let trimmed_len = trimmed.chars().count();
            if trimmed_len >= 4 {
                Some(segment.chars().count())
            } else {
                None
            }
        })
        .collect();
    let sent = if sents.is_empty() {
        0.0
    } else {
        round1(sents.iter().sum::<usize>() as f64 / sents.len() as f64)
    };

    let paras: Vec<usize> = body_lines
        .iter()
        .filter(|line| line.chars().count() > 40 && !LEVEL_PREFIX_RE.is_match(line))
        .map(|line| line.chars().count())
        .collect();
    let para_len = if paras.is_empty() {
        0
    } else {
        ((paras.iter().sum::<usize>() as f64) / (paras.len() as f64)).round() as usize
    };

    let mut h1_titles = Vec::new();
    for cap in H1_RE.captures_iter(&body) {
        if let Some(m) = cap.get(2) {
            let part = SENT_SPLIT_RE.split(m.as_str()).next().unwrap_or("");
            let part = H1_GAP_RE.split(part).next().unwrap_or("");
            let title: String = part.trim().chars().take(40).collect();
            h1_titles.push(title);
        }
    }
    let h1 = h1_titles.len();
    let h2 = H2_RE.find_iter(&body).count();
    let h3 = H3_RE.find_iter(&body).count();
    let yishi = YISHI_RE.find_iter(&plain).count();

    let depunct = QUOTE_STRIP_RE.replace_all(&plain, "");
    let qz_text = depunct.replace("不得不", "＃＃＃");

    let dun_count = plain.matches('、').count();
    let dun = round1(1000.0 * dun_count as f64 / chars as f64);

    let qz = ["应当", "必须", "不得", "严禁"]
        .iter()
        .map(|word| qz_text.matches(word).count())
        .sum();
    let yq = ["要", "切实", "确保", "务必"]
        .iter()
        .map(|word| depunct.matches(word).count())
        .sum();
    let jy = ["建议", "可以", "鼓励", "支持"]
        .iter()
        .map(|word| depunct.matches(word).count())
        .sum();

    let no_placeholders = PLACEHOLDER_STRIP_RE.replace_all(&plain, "");
    let pct = PCT_RE.find_iter(&no_placeholders).count();
    let quote = SHORT_QUOTE_RE.find_iter(&plain).count();
    let quote_long_count = LONG_QUOTE_RE.find_iter(&plain).count();
    let quote_long = round1(1000.0 * quote_long_count as f64 / chars as f64);
    let ascii_quote = plain.matches('"').count();
    let dash = plain.matches("——").count();
    let sections = compute_section_weights(&body_lines);

    Some(Analyzed {
        chars,
        sent,
        h1,
        h1_titles,
        h2,
        h3,
        yishi,
        dun,
        qz,
        yq,
        jy,
        pct,
        quote,
        quote_long,
        paras: paras.len(),
        para_len,
        ascii_quote,
        dash,
        sections,
        plain,
    })
}

#[allow(clippy::cast_precision_loss)]
fn compute_section_weights(body_lines: &[String]) -> Vec<(String, usize, f64)> {
    let mut secs: Vec<(String, usize)> = Vec::new();
    let mut current_name = "导语".to_owned();
    let mut current_chars = 0_usize;
    for line in body_lines {
        if H1_LINE_RE.is_match(line) {
            secs.push((current_name, current_chars));
            let clean = line.trim_start_matches('*');
            current_name = clean.chars().take(16).collect();
            current_chars = 0;
        }
        current_chars += line.chars().count();
    }
    secs.push((current_name, current_chars));
    let total = secs.iter().map(|(_, n)| *n).sum::<usize>().max(1) as f64;
    secs.into_iter()
        .map(|(name, n)| (name, n, round1(100.0 * n as f64 / total)))
        .collect()
}

#[allow(clippy::cast_precision_loss)]
fn match_genres(a: &Analyzed) -> Vec<GenreMatch> {
    let mut out = Vec::with_capacity(GENRE_REFS.len());
    for r in GENRE_REFS {
        let mut pairs: Vec<(f64, RangeRef)> = vec![
            (a.chars as f64, r.chars),
            (a.sent, r.sent),
            (a.h1 as f64, r.h1),
            (a.h2 as f64, r.h2),
            (a.h3 as f64, r.h3),
            (a.yishi as f64, r.yishi),
            (a.dun, r.dun),
            (a.qz as f64, r.qz),
            (a.yq as f64, r.yq),
            (a.jy as f64, r.jy),
            (a.pct as f64, r.pct),
        ];
        if let Some(ql) = r.quote_long {
            pairs.push((a.quote_long, ql));
        }
        let mut sum = 0.0;
        for (actual, range) in &pairs {
            let scale = (range.hi - range.lo).max(range.mid.abs() * 0.3).max(1.0);
            sum += (actual - range.mid).abs() / scale;
        }
        let distance = (sum / pairs.len() as f64 * 100.0).round() / 100.0;
        out.push(GenreMatch {
            genre: r.name.to_owned(),
            family: r.family.to_owned(),
            distance,
        });
    }
    out.sort_by(|left, right| left.distance.total_cmp(&right.distance));
    out
}

#[allow(clippy::cast_precision_loss)]
fn build_statutory_report(
    a: &Analyzed,
    genre: &str,
    matches: Vec<GenreMatch>,
) -> GongwenMetricsReport {
    let (h1_avg_len, punctuation_notes, bad_words) = common_diagnostics(a, None);
    GongwenMetricsReport {
        genre: genre.to_owned(),
        family: "法定公文".to_owned(),
        is_statutory: true,
        statutory_note: Some(format!(
            "{genre}属法定公文，正文结构由制度规范决定，不套用事务材料的统计区间；以下仅检查标点修辞与避坑词。"
        )),
        sample_n: 0,
        id_param: "法定公文：重承启语、表态顺序、规范结语与 GB/T 9704 版式".to_owned(),
        char_count: u32::try_from(a.chars).unwrap_or(u32::MAX),
        avg_sentence_len: a.sent,
        hard_conflicts: Vec::new(),
        soft_hints: Vec::new(),
        metrics: Vec::new(),
        h1_titles: a.h1_titles.clone(),
        h1_avg_len,
        h1_target: None,
        section_weights: build_section_weight_rows(&a.sections),
        focus_summary: None,
        punctuation_notes,
        bad_words,
        family_mismatch_warning: None,
        genre_matches: matches,
    }
}

#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
fn build_genre_report(
    a: &Analyzed,
    r: &GenreRef,
    matches: Vec<GenreMatch>,
) -> GongwenMetricsReport {
    let mut hard_conflicts = Vec::new();
    let mut soft_hints = Vec::new();

    if r.name == "短经验材料" {
        if a.h1 > 1 {
            hard_conflicts.push(ConflictItem {
                key: "h1".to_owned(),
                actual: a.h1.to_string(),
                message: "千字级经验材料不应用多个一级标题".to_owned(),
                basis: "77 篇语料共 3 个一级标题".to_owned(),
            });
        }
        if !(700..=2000).contains(&a.chars) {
            hard_conflicts.push(ConflictItem {
                key: "chars".to_owned(),
                actual: a.chars.to_string(),
                message: "短经验材料篇幅应在 700-2000 字".to_owned(),
                basis: "语料区间 558-3022，中位 1119".to_owned(),
            });
        }
    } else {
        if a.chars < 1200 {
            hard_conflicts.push(ConflictItem {
                key: "chars".to_owned(),
                actual: a.chars.to_string(),
                message: "公文族篇幅不应低于 1200 字（低于此值应按党建族短经验材料写）".to_owned(),
                basis: "公文语料最短 1423 字".to_owned(),
            });
        }
        if r.name == "经验总结" && a.pct != 0 {
            hard_conflicts.push(ConflictItem {
                key: "pct".to_owned(),
                actual: a.pct.to_string(),
                message: "经验总结不用百分比".to_owned(),
                basis: "8 篇语料 100% 零百分比".to_owned(),
            });
        }
        if r.name == "领导讲话" && a.h3 != 0 {
            hard_conflicts.push(ConflictItem {
                key: "h3".to_owned(),
                actual: a.h3.to_string(),
                message: "领导讲话不用三级标题".to_owned(),
                basis: "44 篇语料三级标题总数为 0".to_owned(),
            });
        }
        if r.name == "工作意见" && a.h3 > 2 {
            hard_conflicts.push(ConflictItem {
                key: "h3".to_owned(),
                actual: a.h3.to_string(),
                message: "工作意见几乎不用三级标题".to_owned(),
                basis: "25 篇语料平均 0.1 个，最多 2 个".to_owned(),
            });
        }
    }

    // Soft hints
    if r.name == "工作方案" && a.h3 < 3 {
        soft_hints.push(ConflictItem {
            key: "h3".to_owned(),
            actual: a.h3.to_string(),
            message: "工作方案通常有三级标题（\"1.\"）".to_owned(),
            basis: "语料平均 11.5 个，但 10 篇中 3 篇为 0（存在无三级标题变体）".to_owned(),
        });
    }
    if r.name == "工作意见" && a.h2 < 5 {
        soft_hints.push(ConflictItem {
            key: "h2".to_owned(),
            actual: a.h2.to_string(),
            message: "工作意见通常有较多二级标题（\"（一）\"）".to_owned(),
            basis: "语料平均 13.2 个，但存在平行一级标题扁平变体".to_owned(),
        });
    }
    if r.name == "调研报告" && a.yishi < 3 {
        soft_hints.push(ConflictItem {
            key: "yishi".to_owned(),
            actual: a.yishi.to_string(),
            message: "调研报告通常用\"一是二是\"做段内分层".to_owned(),
            basis: "语料中位 9 次，但四分之一的作品完全不用".to_owned(),
        });
    }

    let mut metrics = vec![
        row("chars", "字数", a.chars as f64, r.chars),
        row("sent", "平均句长", a.sent, r.sent),
        row("h1", "一级标题", a.h1 as f64, r.h1),
        row("h2", "二级标题", a.h2 as f64, r.h2),
        row("h3", "三级标题", a.h3 as f64, r.h3),
        row("yishi", "\"一是二是\"", a.yishi as f64, r.yishi),
        row("dun", "顿号密度‰", a.dun, r.dun),
        row("qz", "强制词", a.qz as f64, r.qz),
        row("yq", "要求词", a.yq as f64, r.yq),
        row("jy", "建议词", a.jy as f64, r.jy),
        row("pct", "百分比", a.pct as f64, r.pct),
    ];
    if let Some(paras) = r.paras {
        metrics.push(row("paras", "段落数", a.paras as f64, paras));
    }
    if let Some(para_len) = r.para_len {
        metrics.push(row("para_len", "段落长度", a.para_len as f64, para_len));
    }
    if let Some(quote) = r.quote {
        metrics.push(row("quote", "引号概念", a.quote as f64, quote));
    }
    if let Some(quote_long) = r.quote_long {
        metrics.push(row("quote_long", "长引语‰", a.quote_long, quote_long));
    }

    let (h1_avg_len, mut punctuation_notes, bad_words) = common_diagnostics(a, Some(r));
    if (a.qz as f64) > r.qz.hi {
        punctuation_notes.push(format!(
            "强制词超配额（实测 {} > 上限 {}）。\"必须/应当/不得\"宜少用，可改用\"不能/一律取消/一并纠正\"。",
            a.qz,
            fmt_num(r.qz.hi)
        ));
    }

    let section_weights = build_section_weight_rows(&a.sections);
    let focus_summary = r.focus.and_then(|(lo, hi, mid, note)| {
        if a.sections.len() <= 1 {
            return None;
        }
        let heaviest = section_weights.iter().find(|sec| sec.is_heaviest)?;
        Some(format!(
            "最重一段 {:.1}%（语料中位 {}%，常见 {}-{}%，{}）",
            heaviest.percent,
            fmt_num(mid),
            fmt_num(lo),
            fmt_num(hi),
            note
        ))
    });

    let family_mismatch_warning = matches.first().and_then(|top| {
        if top.family == r.family {
            None
        } else {
            Some(format!(
                "当前按「{}」（{}）校验，但参数更像「{}」（{}，距离 {:.2}）；两族参数互斥，请确认文体族。",
                r.name, r.family, top.genre, top.family, top.distance
            ))
        }
    });

    let h1_target = if r.is_business_h1 {
        Some("4-12 字（业务类）".to_owned())
    } else {
        Some("14-24 字（分析类）".to_owned())
    };

    GongwenMetricsReport {
        genre: r.name.to_owned(),
        family: r.family.to_owned(),
        is_statutory: false,
        statutory_note: None,
        sample_n: r.sample_n,
        id_param: r.id_param.to_owned(),
        char_count: u32::try_from(a.chars).unwrap_or(u32::MAX),
        avg_sentence_len: a.sent,
        hard_conflicts,
        soft_hints,
        metrics,
        h1_titles: a.h1_titles.clone(),
        h1_avg_len,
        h1_target,
        section_weights,
        focus_summary,
        punctuation_notes,
        bad_words,
        family_mismatch_warning,
        genre_matches: matches,
    }
}

#[allow(clippy::cast_precision_loss)]
fn common_diagnostics(
    a: &Analyzed,
    _genre_ref: Option<&GenreRef>,
) -> (f64, Vec<String>, Vec<BadWordHit>) {
    let h1_avg_len = if a.h1_titles.is_empty() {
        0.0
    } else {
        let sum: usize = a.h1_titles.iter().map(|t| t.chars().count()).sum();
        round1(sum as f64 / a.h1_titles.len() as f64)
    };

    let mut notes = Vec::new();
    if a.dash > 1 {
        notes.push(format!(
            "正文破折号 {} 个（公文语料平均 0.2-0.9 个/篇，建议不超过 1 个）",
            a.dash
        ));
    }

    let mut non_quote_colons = 0_usize;
    for cap in COLON_RE.captures_iter(&a.plain) {
        let before = cap.get(1).map_or("", |m| m.as_str()).trim();
        if COLON_LEVEL_RE.is_match(before)
            || COLON_QUOTE_RE.is_match(before)
            || COLON_ORG_RE.is_match(before)
            || before.contains("待补")
            || before.contains("待核")
        {
            continue;
        }
        non_quote_colons += 1;
    }
    if non_quote_colons > 0 {
        notes.push(format!(
            "非引语冒号 {non_quote_colons} 处（冒号建议只用于引语引入、主送机关或层次标题）"
        ));
    }

    let depunct_meta = QUOTE_FULL_RE.replace_all(&a.plain, "");
    let mut meta_hits: Vec<String> = Vec::new();
    for m in META_WORD_RE.find_iter(&depunct_meta) {
        let word = m.as_str().to_owned();
        if !meta_hits.contains(&word) {
            meta_hits.push(word);
        }
    }
    if !meta_hits.is_empty() {
        notes.push(format!("元评论词：{}", meta_hits.join("、")));
    }

    if a.ascii_quote > 0 {
        notes.push(format!(
            "检出 {} 个英文直角引号(\")，建议统一改为中文弯引号（“”）",
            a.ascii_quote
        ));
    }

    let bad_words = BAD_WORDS
        .iter()
        .filter(|(word, _)| a.plain.contains(*word))
        .map(|(word, reason)| BadWordHit {
            word: (*word).to_owned(),
            reason: (*reason).to_owned(),
        })
        .collect();

    (h1_avg_len, notes, bad_words)
}

fn build_section_weight_rows(sections: &[(String, usize, f64)]) -> Vec<SectionWeight> {
    let heaviest_idx = sections
        .iter()
        .enumerate()
        .filter(|(_, (name, _, _))| name != "导语")
        .max_by(|(_, left), (_, right)| left.2.total_cmp(&right.2))
        .map(|(idx, _)| idx);

    sections
        .iter()
        .enumerate()
        .map(|(idx, (name, chars, pct))| SectionWeight {
            name: name.clone(),
            chars: u32::try_from(*chars).unwrap_or(u32::MAX),
            percent: *pct,
            is_heaviest: heaviest_idx == Some(idx),
        })
        .collect()
}

fn row(key: &str, label: &str, actual: f64, range: RangeRef) -> MetricRow {
    MetricRow {
        key: key.to_owned(),
        label: label.to_owned(),
        actual,
        median: range.mid,
        low: range.lo,
        high: range.hi,
        in_range: actual >= range.lo && actual <= range.hi,
    }
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn fmt_num(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{:.0}", value.round())
    } else {
        format!("{value:.1}")
    }
}
