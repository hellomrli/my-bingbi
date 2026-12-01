use odoc_export::write_docx;
use odoc_lint::analyze_gongwen;
use odoc_model::{ODoc, apply_markdown};
use odoc_skill::{SkillRegistry, import_skill_directory};
use std::path::PathBuf;

fn metric_val(report: &odoc_lint::GongwenMetricsReport, key: &str) -> f64 {
    report
        .metrics
        .iter()
        .find(|row| row.key == key)
        .unwrap_or_else(|| panic!("missing metric {key}"))
        .actual
}

/// Verifies full compatibility with a real `lieflat-gongwen` repository when `LIEFLAT_GONGWEN_DIR`
/// is supplied in the environment:
/// 1. `odoc-skill` imports and reads `SKILL.md`, `参数卡.md`, section slicing on `文章结构模板.md`
/// 2. Rust native `odoc-lint` produces exact numeric parity with `scripts/check_params.py`
/// 3. `odoc-model` + `odoc-export` produces valid GB/T 9704 `.docx` bytes from real samples
#[test]
fn real_lieflat_gongwen_parity_and_docx_export() {
    let Ok(dir) = std::env::var("LIEFLAT_GONGWEN_DIR") else {
        return;
    };
    let repo = PathBuf::from(dir);
    assert!(
        repo.join("SKILL.md").is_file(),
        "SKILL.md missing in {repo:?}"
    );

    // 1. Skill import + progressive reading
    let temp = tempfile::tempdir().expect("tempdir");
    let imported = import_skill_directory(&repo, temp.path()).expect("import lieflat-gongwen");
    assert_eq!(imported.id, "lieflat-gongwen");
    assert!(imported.has_scripts);
    assert!(imported.file_count >= 30);

    let (registry, issues) = SkillRegistry::load_with_roots(None, Some(temp.path()));
    assert!(
        issues.is_empty(),
        "unexpected skill load issues: {issues:?}"
    );
    let skill = registry.get("lieflat-gongwen").expect("skill present");

    let section = skill
        .read_section("公文语料/文章结构模板.md", "调研报告")
        .expect("section read")
        .expect("调研报告 section exists");
    assert!(section.content.contains("调研报告"));

    // 2. Exact numerical parity against official `scripts/check_params.py`
    // Case A: 工作方案
    let plan_md = std::fs::read_to_string(
        repo.join("示例/工作方案_电动自行车充停设施补建和隐患整治攻坚方案.md"),
    )
    .expect("read plan");
    let plan = analyze_gongwen(&plan_md, Some("工作方案")).expect("analyze plan");
    assert!(plan.hard_conflicts.is_empty());
    assert_eq!(metric_val(&plan, "chars"), 3148.0);
    assert_eq!(metric_val(&plan, "sent"), 45.0);
    assert_eq!(metric_val(&plan, "h1"), 4.0);
    assert_eq!(metric_val(&plan, "h2"), 9.0);
    assert_eq!(metric_val(&plan, "h3"), 11.0);
    assert_eq!(metric_val(&plan, "yishi"), 0.0);
    assert_eq!(metric_val(&plan, "dun"), 21.9);
    assert_eq!(metric_val(&plan, "qz"), 2.0);
    assert_eq!(metric_val(&plan, "yq"), 23.0);
    assert_eq!(metric_val(&plan, "jy"), 7.0);
    assert_eq!(metric_val(&plan, "pct"), 0.0);
    assert_eq!(plan.h1_avg_len, 4.0);

    // Case B: 调研报告
    let survey_md =
        std::fs::read_to_string(repo.join("示例/调研报告_制造业人工智能应用情况调研报告.md"))
            .expect("read survey");
    let survey = analyze_gongwen(&survey_md, Some("调研报告")).expect("analyze survey");
    assert!(survey.hard_conflicts.is_empty());
    assert_eq!(metric_val(&survey, "chars"), 4091.0);
    assert_eq!(metric_val(&survey, "sent"), 43.3);
    assert_eq!(metric_val(&survey, "h1"), 4.0);
    assert_eq!(metric_val(&survey, "h2"), 7.0);
    assert_eq!(metric_val(&survey, "h3"), 0.0);
    assert_eq!(metric_val(&survey, "yishi"), 12.0);
    assert_eq!(metric_val(&survey, "dun"), 24.7);
    assert_eq!(metric_val(&survey, "qz"), 1.0);
    assert_eq!(metric_val(&survey, "yq"), 24.0);
    assert_eq!(metric_val(&survey, "jy"), 3.0);
    assert_eq!(metric_val(&survey, "pct"), 0.0);
    assert_eq!(survey.h1_avg_len, 19.0);

    // Case C: 党建短经验材料
    let party_md =
        std::fs::read_to_string(repo.join("示例/党建经验材料_把组织优势转化为发展胜势.md"))
            .expect("read party");
    let party = analyze_gongwen(&party_md, Some("短经验材料")).expect("analyze party");
    assert!(party.hard_conflicts.is_empty());
    assert_eq!(metric_val(&party, "chars"), 1272.0);
    assert_eq!(metric_val(&party, "sent"), 44.7);
    assert_eq!(metric_val(&party, "h1"), 0.0);
    assert_eq!(metric_val(&party, "h2"), 0.0);
    assert_eq!(metric_val(&party, "h3"), 0.0);
    assert_eq!(metric_val(&party, "yishi"), 0.0);
    assert_eq!(metric_val(&party, "dun"), 23.6);
    assert_eq!(metric_val(&party, "qz"), 0.0);
    assert_eq!(metric_val(&party, "yq"), 3.0);
    assert_eq!(metric_val(&party, "jy"), 1.0);
    assert_eq!(metric_val(&party, "pct"), 0.0);
    assert_eq!(metric_val(&party, "paras"), 6.0);
    assert_eq!(metric_val(&party, "para_len"), 208.0);
    assert_eq!(metric_val(&party, "quote"), 11.0);
    assert_eq!(metric_val(&party, "quote_long"), 3.1);

    // 3. End-to-end Markdown -> ODoc -> GB/T 9704 DOCX export
    for (title, md) in [
        ("电动自行车充停设施补建和安全隐患整治攻坚工作方案", &plan_md),
        ("制造业人工智能应用情况调研报告", &survey_md),
        ("把组织优势转化为发展胜势", &party_md),
    ] {
        let mut doc = ODoc::empty();
        apply_markdown(&mut doc, Some(title), md);
        let docx_bytes = write_docx(&doc).expect("write GB/T 9704 docx");
        assert!(docx_bytes.len() > 2000);
        assert_eq!(
            &docx_bytes[..2],
            b"PK",
            "DOCX must be a valid ZIP container"
        );
    }
}
