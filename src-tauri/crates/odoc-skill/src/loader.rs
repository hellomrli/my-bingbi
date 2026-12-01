use crate::types::{SkillError, SkillFileEntry, SkillFileSlice, SkillSource, SkillSummary};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

const SKILL_ENTRY_FILE: &str = "SKILL.md";
const MAX_READ_FILE_BYTES: u64 = 1024 * 1024;
const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_IMPORT_FILES: usize = 1024;
const DEFAULT_MAX_LINES: usize = 320;
const MAX_RETURN_BYTES: usize = 40 * 1024;
const MAX_SCRIPT_OUTPUT_BYTES: usize = 64 * 1024;

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".github",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    "assets",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "md", "markdown", "txt", "yaml", "yml", "json", "toml", "py", "csv",
];

#[derive(Debug, Deserialize, Default)]
struct SkillFrontmatter {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoadedSkill {
    root: PathBuf,
    canonical_root: PathBuf,
    summary: SkillSummary,
    files: Vec<SkillFileEntry>,
}

impl LoadedSkill {
    /// Loads a standard `SKILL.md` directory.
    ///
    /// # Errors
    ///
    /// Returns [`SkillError`] when the directory is invalid, contains symlinks, or lacks `SKILL.md`.
    pub fn load(root: impl AsRef<Path>, source: SkillSource) -> Result<Self, SkillError> {
        let root = root.as_ref();
        validate_dir(root)?;
        let canonical_root = fs::canonicalize(root)?;
        let skill_md_path = root.join(SKILL_ENTRY_FILE);
        let md_meta = fs::symlink_metadata(&skill_md_path)
            .map_err(|_| SkillError::MissingSkillManifest(root.display().to_string()))?;
        if md_meta.file_type().is_symlink() || !md_meta.is_file() {
            return Err(SkillError::MissingSkillManifest(root.display().to_string()));
        }
        let raw_md = read_utf8_limited(&skill_md_path)?;
        let dir_name = root
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| SkillError::InvalidDirectory(root.display().to_string()))?;

        let (frontmatter, body) = parse_frontmatter(&raw_md);
        let id = sanitize_skill_id(frontmatter.name.as_deref().unwrap_or(dir_name));
        let name = frontmatter
            .name
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| dir_name.to_owned());
        let description = frontmatter
            .description
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| first_summary_line(body));

        let files = collect_skill_files(root, &canonical_root)?;
        let has_scripts = files.iter().any(|entry| entry.is_script);
        let file_count = u32::try_from(files.len()).unwrap_or(u32::MAX);

        Ok(Self {
            root: root.to_path_buf(),
            canonical_root,
            summary: SkillSummary {
                id,
                name,
                description,
                source,
                has_scripts,
                file_count,
                root_path: root.to_string_lossy().into_owned(),
            },
            files,
        })
    }

    pub const fn summary(&self) -> &SkillSummary {
        &self.summary
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Lists indexed text/script files inside the skill, optionally filtered by relative prefix.
    pub fn list_files(&self, subdir: Option<&str>) -> Vec<SkillFileEntry> {
        let prefix = subdir
            .map(|value| value.trim().replace('\\', "/"))
            .map(|value| value.trim_matches('/').to_owned())
            .filter(|value| !value.is_empty());
        match prefix {
            None => self.files.clone(),
            Some(prefix) => self
                .files
                .iter()
                .filter(|entry| {
                    entry.path == prefix || entry.path.starts_with(&format!("{prefix}/"))
                })
                .cloned()
                .collect(),
        }
    }

    /// Reads the entire `SKILL.md` entry file.
    ///
    /// # Errors
    ///
    /// Returns [`SkillError`] when `SKILL.md` cannot be read safely.
    pub fn read_manifest_body(&self) -> Result<String, SkillError> {
        let path = self.checked_path(SKILL_ENTRY_FILE)?;
        read_utf8_limited(&path)
    }

    /// Reads a UTF-8 file inside the skill with optional 1-based line slicing.
    ///
    /// # Errors
    ///
    /// Returns [`SkillError`] when the path escapes the skill root, is missing, or is too large.
    pub fn read_file(
        &self,
        relative_path: &str,
        start_line: Option<usize>,
        end_line: Option<usize>,
    ) -> Result<SkillFileSlice, SkillError> {
        let normalized = normalize_rel_path(relative_path)?;
        let path = self.checked_path(&normalized)?;
        let raw = read_utf8_limited(&path)?;
        let lines: Vec<&str> = raw.lines().collect();
        let total_lines = lines.len();
        if total_lines == 0 {
            return Ok(SkillFileSlice {
                path: normalized,
                total_lines: 0,
                start_line: 1,
                end_line: 0,
                content: String::new(),
                truncated: false,
            });
        }
        let start = start_line.unwrap_or(1).max(1).min(total_lines);
        let requested_end = end_line
            .unwrap_or_else(|| start.saturating_add(DEFAULT_MAX_LINES - 1))
            .max(start)
            .min(total_lines);

        let mut content = String::new();
        let mut actual_end = start - 1;
        let mut truncated = requested_end < total_lines;
        for (offset, line) in lines[(start - 1)..requested_end].iter().enumerate() {
            if !content.is_empty() && content.len() + line.len() + 1 > MAX_RETURN_BYTES {
                truncated = true;
                break;
            }
            if !content.is_empty() {
                content.push('\n');
            }
            content.push_str(line);
            actual_end = start + offset;
        }
        Ok(SkillFileSlice {
            path: normalized,
            total_lines,
            start_line: start,
            end_line: actual_end,
            content,
            truncated,
        })
    }

    /// Reads a single Markdown section matching `heading_query` (for progressive loading).
    ///
    /// # Errors
    ///
    /// Returns [`SkillError`] when the file cannot be read safely.
    pub fn read_section(
        &self,
        relative_path: &str,
        heading_query: &str,
    ) -> Result<Option<SkillFileSlice>, SkillError> {
        let query = heading_query.trim();
        if query.is_empty() {
            return Ok(None);
        }
        let normalized = normalize_rel_path(relative_path)?;
        let path = self.checked_path(&normalized)?;
        let raw = read_utf8_limited(&path)?;
        let lines: Vec<&str> = raw.lines().collect();
        let total_lines = lines.len();

        let mut found: Option<(usize, usize)> = None;
        for (idx, line) in lines.iter().enumerate() {
            if let Some((level, title)) = markdown_heading(line)
                && title.contains(query)
            {
                found = Some((idx, level));
                break;
            }
        }
        let Some((start_idx, start_level)) = found else {
            return Ok(None);
        };
        let mut end_idx = total_lines;
        for (idx, line) in lines.iter().enumerate().skip(start_idx + 1) {
            if let Some((level, _)) = markdown_heading(line)
                && level <= start_level
            {
                end_idx = idx;
                break;
            }
        }
        let mut content = lines[start_idx..end_idx].join("\n");
        let mut truncated = false;
        if content.len() > MAX_RETURN_BYTES {
            let cut = floor_char_boundary(&content, MAX_RETURN_BYTES);
            content.truncate(cut);
            truncated = true;
        }
        Ok(Some(SkillFileSlice {
            path: normalized,
            total_lines,
            start_line: start_idx + 1,
            end_line: end_idx,
            content,
            truncated,
        }))
    }

    /// Runs an allowlisted Python script under `scripts/` inside the skill directory.
    ///
    /// # Errors
    ///
    /// Returns [`SkillError`] when the script is outside `scripts/`, not a `.py` file, or fails.
    pub fn run_python_script(
        &self,
        script_relative_path: &str,
        args: &[String],
    ) -> Result<String, SkillError> {
        let normalized = normalize_rel_path(script_relative_path)?;
        let is_py = Path::new(&normalized)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("py"));
        if !normalized.starts_with("scripts/") || !is_py {
            return Err(SkillError::DisallowedScript(normalized));
        }
        let script_path = self.checked_path(&normalized)?;
        let python = find_python_binary().ok_or_else(|| {
            SkillError::ScriptFailed("未检测到本机 Python 环境，已回退内置体检器。".to_owned())
        })?;
        let output = Command::new(python)
            .arg(&script_path)
            .args(args)
            .current_dir(&self.root)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .output()
            .map_err(|error| SkillError::ScriptFailed(error.to_string()))?;

        let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            if !combined.is_empty() {
                combined.push('\n');
            }
            combined.push_str(&stderr);
        }
        if combined.len() > MAX_SCRIPT_OUTPUT_BYTES {
            let cut = floor_char_boundary(&combined, MAX_SCRIPT_OUTPUT_BYTES);
            combined.truncate(cut);
            combined.push_str("\n...[输出已截断]");
        }
        Ok(combined)
    }

    fn checked_path(&self, normalized_rel: &str) -> Result<PathBuf, SkillError> {
        let rel = Path::new(normalized_rel);
        let full = self.root.join(rel);
        let meta = fs::symlink_metadata(&full)
            .map_err(|_| SkillError::FileNotFound(normalized_rel.to_owned()))?;
        if meta.file_type().is_symlink() {
            return Err(SkillError::SymlinkNotAllowed(normalized_rel.to_owned()));
        }
        if !meta.is_file() {
            return Err(SkillError::FileNotFound(normalized_rel.to_owned()));
        }
        if meta.len() > MAX_READ_FILE_BYTES {
            return Err(SkillError::FileTooLarge {
                path: normalized_rel.to_owned(),
                limit: MAX_READ_FILE_BYTES,
            });
        }
        let canonical = fs::canonicalize(&full)?;
        if !canonical.starts_with(&self.canonical_root) {
            return Err(SkillError::UnsafePath(normalized_rel.to_owned()));
        }
        Ok(full)
    }
}

#[derive(Debug, Default, Clone)]
pub struct SkillRegistry {
    skills: BTreeMap<String, LoadedSkill>,
}

impl SkillRegistry {
    /// Loads built-in skills and optional user-installed skills.
    ///
    /// User skills override or extend built-in skills cleanly without crashing on a bad folder.
    pub fn load_with_roots(
        builtin_root: Option<&Path>,
        user_root: Option<&Path>,
    ) -> (Self, Vec<String>) {
        let mut registry = Self::default();
        let mut issues = Vec::new();
        if let Some(root) = builtin_root {
            registry.scan_root(root, SkillSource::Builtin, &mut issues);
        }
        if let Some(root) = user_root {
            registry.scan_root(root, SkillSource::User, &mut issues);
        }
        (registry, issues)
    }

    fn scan_root(&mut self, root: &Path, source: SkillSource, issues: &mut Vec<String>) {
        if !root.exists() {
            return;
        }
        if let Err(error) = validate_dir(root) {
            issues.push(error.to_string());
            return;
        }
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        dirs.sort();
        for dir in dirs {
            let Ok(meta) = fs::symlink_metadata(&dir) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                issues.push(format!("已跳过符号链接技能目录：{}", dir.display()));
                continue;
            }
            if !meta.is_dir() || !dir.join(SKILL_ENTRY_FILE).is_file() {
                continue;
            }
            match LoadedSkill::load(&dir, source) {
                Ok(skill) => {
                    self.skills.insert(skill.summary.id.clone(), skill);
                }
                Err(error) => issues.push(format!("{}：{error}", dir.display())),
            }
        }
    }

    pub fn summaries(&self) -> Vec<SkillSummary> {
        self.skills
            .values()
            .map(|skill| skill.summary.clone())
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<&LoadedSkill> {
        self.skills.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &LoadedSkill> {
        self.skills.values()
    }

    #[must_use]
    pub fn active(&self, active_ids: &[String]) -> Self {
        if active_ids.is_empty() {
            return self.clone();
        }
        let skills = self
            .skills
            .iter()
            .filter(|(id, _)| active_ids.contains(id))
            .map(|(id, skill)| (id.clone(), skill.clone()))
            .collect();
        Self { skills }
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }
}

/// Copies a local `SKILL.md` folder (for example a cloned `lieflat-gongwen` repo) into `user_root`.
///
/// # Errors
///
/// Returns [`SkillError`] if the source directory lacks `SKILL.md`, contains unsafe links, or
/// exceeds size limits.
pub fn import_skill_directory(
    source_dir: impl AsRef<Path>,
    user_root: impl AsRef<Path>,
) -> Result<SkillSummary, SkillError> {
    let source_dir = source_dir.as_ref();
    let preview = LoadedSkill::load(source_dir, SkillSource::User)?;
    let user_root = user_root.as_ref();
    fs::create_dir_all(user_root)?;
    let target_dir = user_root.join(&preview.summary.id);
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)?;
    }
    fs::create_dir_all(&target_dir)?;

    let mut copied_files = 0_usize;
    let mut copied_bytes = 0_u64;
    for entry in WalkDir::new(source_dir)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| IGNORED_DIRS.contains(&name))
        })
    {
        let entry = entry.map_err(|error| SkillError::Io(std::io::Error::other(error)))?;
        let rel = entry
            .path()
            .strip_prefix(source_dir)
            .map_err(|_| SkillError::UnsafePath(entry.path().display().to_string()))?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let dest = target_dir.join(rel);
        if meta.is_dir() {
            fs::create_dir_all(&dest)?;
        } else if meta.is_file() {
            copied_files = copied_files.saturating_add(1);
            if copied_files > MAX_IMPORT_FILES {
                let _ = fs::remove_dir_all(&target_dir);
                return Err(SkillError::SkillLimitExceeded("too many files in skill"));
            }
            copied_bytes = copied_bytes.saturating_add(meta.len());
            if copied_bytes > MAX_IMPORT_BYTES {
                let _ = fs::remove_dir_all(&target_dir);
                return Err(SkillError::SkillLimitExceeded(
                    "skill exceeds 64 MiB import limit",
                ));
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), &dest)?;
        }
    }

    let imported = LoadedSkill::load(&target_dir, SkillSource::User)?;
    Ok(imported.summary)
}

/// Deletes a user-installed skill directory from `user_root`.
///
/// # Errors
///
/// Returns [`SkillError`] when the ID is unsafe or removal fails.
pub fn remove_user_skill(skill_id: &str, user_root: impl AsRef<Path>) -> Result<bool, SkillError> {
    let cleaned = sanitize_skill_id(skill_id);
    if cleaned != skill_id || cleaned.is_empty() {
        return Err(SkillError::UnsafePath(skill_id.to_owned()));
    }
    let target = user_root.as_ref().join(cleaned);
    if !target.exists() {
        return Ok(false);
    }
    let meta = fs::symlink_metadata(&target)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(SkillError::UnsafePath(skill_id.to_owned()));
    }
    fs::remove_dir_all(&target)?;
    Ok(true)
}

fn validate_dir(path: &Path) -> Result<(), SkillError> {
    let meta = fs::symlink_metadata(path)
        .map_err(|_| SkillError::InvalidDirectory(path.display().to_string()))?;
    if meta.file_type().is_symlink() {
        return Err(SkillError::SymlinkNotAllowed(path.display().to_string()));
    }
    if !meta.is_dir() {
        return Err(SkillError::InvalidDirectory(path.display().to_string()));
    }
    Ok(())
}

fn collect_skill_files(
    root: &Path,
    canonical_root: &Path,
) -> Result<Vec<SkillFileEntry>, SkillError> {
    let mut entries = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| IGNORED_DIRS.contains(&name))
        })
    {
        let entry = entry.map_err(|error| SkillError::Io(std::io::Error::other(error)))?;
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.file_type().is_symlink() {
            return Err(SkillError::SymlinkNotAllowed(
                entry.path().display().to_string(),
            ));
        }
        if !meta.is_file() {
            continue;
        }
        let canonical = fs::canonicalize(entry.path())?;
        if !canonical.starts_with(canonical_root) {
            return Err(SkillError::UnsafePath(entry.path().display().to_string()));
        }
        let rel = entry
            .path()
            .strip_prefix(root)
            .map_err(|_| SkillError::UnsafePath(entry.path().display().to_string()))?;
        let normalized = path_to_slashes(rel);
        let ext = entry
            .path()
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase);
        if !ext
            .as_deref()
            .is_some_and(|value| TEXT_EXTENSIONS.contains(&value))
        {
            continue;
        }
        let is_script = normalized.starts_with("scripts/") && ext.as_deref() == Some("py");
        entries.push(SkillFileEntry {
            path: normalized,
            size_bytes: meta.len(),
            is_script,
        });
    }
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(entries)
}

fn read_utf8_limited(path: &Path) -> Result<String, SkillError> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(SkillError::SymlinkNotAllowed(path.display().to_string()));
    }
    if meta.len() > MAX_READ_FILE_BYTES {
        return Err(SkillError::FileTooLarge {
            path: path.display().to_string(),
            limit: MAX_READ_FILE_BYTES,
        });
    }
    Ok(fs::read_to_string(path)?)
}

fn parse_frontmatter(raw: &str) -> (SkillFrontmatter, &str) {
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let Some(rest) = trimmed
        .strip_prefix("---\r\n")
        .or_else(|| trimmed.strip_prefix("---\n"))
    else {
        return (SkillFrontmatter::default(), trimmed);
    };
    let end_marker = rest
        .find("\n---\r\n")
        .map(|pos| (pos, 6))
        .or_else(|| rest.find("\n---\n").map(|pos| (pos, 5)))
        .or_else(|| rest.find("\r\n---\r\n").map(|pos| (pos, 7)))
        .or_else(|| rest.find("\r\n---\n").map(|pos| (pos, 6)));
    let Some((end, skip)) = end_marker else {
        return (SkillFrontmatter::default(), trimmed);
    };
    let yaml_block = &rest[..end];
    let body = &rest[(end + skip)..];
    let frontmatter = serde_yaml::from_str::<SkillFrontmatter>(yaml_block).unwrap_or_default();
    (frontmatter, body)
}

fn first_summary_line(body: &str) -> String {
    for line in body.lines() {
        let trimmed = line.trim().trim_start_matches('#').trim();
        if !trimmed.is_empty() {
            return trimmed.chars().take(180).collect();
        }
    }
    "公文写作技能".to_owned()
}

fn sanitize_skill_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "custom-skill".to_owned()
    } else {
        trimmed
    }
}

fn normalize_rel_path(raw: &str) -> Result<String, SkillError> {
    let replaced = raw.trim().replace('\\', "/");
    let cleaned = replaced.strip_prefix("./").unwrap_or(&replaced);
    if cleaned.is_empty() || cleaned.len() > 512 || cleaned.chars().any(char::is_control) {
        return Err(SkillError::UnsafePath(raw.to_owned()));
    }
    let path = Path::new(cleaned);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(SkillError::UnsafePath(raw.to_owned()));
    }
    Ok(path_to_slashes(path))
}

fn path_to_slashes(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn markdown_heading(line: &str) -> Option<(usize, &str)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    Some((hashes, rest.trim()))
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn find_python_binary() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|&candidate| {
        Command::new(candidate)
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success())
    })
}
