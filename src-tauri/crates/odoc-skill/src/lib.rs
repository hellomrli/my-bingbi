mod loader;
mod types;

pub use loader::{LoadedSkill, SkillRegistry, import_skill_directory, remove_user_skill};
pub use types::{SkillError, SkillFileEntry, SkillFileSlice, SkillSource, SkillSummary};

/// Emits the frontend declarations owned by this crate.
pub fn typescript_bindings() -> String {
    use ts_rs::TS;

    let declarations = [
        SkillSource::decl(),
        SkillSummary::decl(),
        SkillFileEntry::decl(),
        SkillFileSlice::decl(),
    ];
    format!(
        "// This file is generated from src-tauri/crates/odoc-skill. Do not edit by hand.\n\nexport {}\n",
        declarations.join("\n\nexport ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn loads_skill_with_frontmatter_chinese_paths_and_section_slicing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let skill_dir = dir.path().join("demo-gongwen");
        fs::create_dir_all(skill_dir.join("公文语料")).expect("mkdir");
        fs::create_dir_all(skill_dir.join("scripts")).expect("mkdir");
        fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: lieflat-gongwen\ndescription: 基于真实语料的公文写作 skill\n---\n\n# 标题\n正文内容\n",
        )
        .expect("write skill");
        fs::write(
            skill_dir.join("公文语料/文章结构模板.md"),
            "# 模板总览\n\n## 一、调研报告\n骨架：背景+问题+建议\n重心均衡\n\n## 二、工作方案\n骨架：目标+任务+保障\n",
        )
        .expect("write templates");
        fs::write(skill_dir.join("scripts/check_params.py"), "print('ok')\n")
            .expect("write script");

        let (registry, issues) = SkillRegistry::load_with_roots(Some(dir.path()), None);
        assert_eq!(issues, Vec::<String>::new());
        let skill = registry.get("lieflat-gongwen").expect("skill loaded");
        assert_eq!(skill.summary().name, "lieflat-gongwen");
        assert!(skill.summary().has_scripts);
        assert!(
            skill
                .list_files(Some("公文语料"))
                .iter()
                .any(|f| f.path == "公文语料/文章结构模板.md")
        );

        let section = skill
            .read_section("公文语料/文章结构模板.md", "调研报告")
            .expect("section read")
            .expect("section found");
        assert!(section.content.contains("骨架：背景+问题+建议"));
        assert!(!section.content.contains("工作方案"));

        // Path traversal must be rejected.
        assert!(skill.read_file("../outside.txt", None, None).is_err());
    }

    #[test]
    fn imports_and_removes_user_skill_cleanly() {
        let src = tempfile::tempdir().expect("src");
        let user_root = tempfile::tempdir().expect("user");
        fs::write(
            src.path().join("SKILL.md"),
            "---\nname: my-custom-skill\ndescription: 自定义写作方法\n---\n# 内容\n",
        )
        .expect("write");
        let summary = import_skill_directory(src.path(), user_root.path()).expect("import");
        assert_eq!(summary.id, "my-custom-skill");
        assert!(user_root.path().join("my-custom-skill/SKILL.md").is_file());
        assert!(remove_user_skill("my-custom-skill", user_root.path()).expect("remove"));
        assert!(!user_root.path().join("my-custom-skill").exists());
    }
}
