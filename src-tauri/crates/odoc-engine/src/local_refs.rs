//! Sandboxed read-only search and line-sliced reading over user-configured local reference folders.

use odoc_export::extract_reference_text;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

const MAX_FILES_SCANNED: usize = 500;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_EXTRACTED_CHARS: usize = 200_000;
const DEFAULT_READ_LINES: usize = 180;
const MAX_READ_LINES: usize = 400;
const MAX_READ_CHARS: usize = 12_000;
const MAX_LIST_ENTRIES: usize = 40;
const SNIPPET_RADIUS_CHARS: usize = 90;

const TEXT_EXTENSIONS: &[&str] = &["md", "markdown", "txt", "csv", "json", "yaml", "yml"];
const BINARY_EXTENSIONS: &[&str] = &["pdf", "ofd", "doc", "docx", "xlsx", "xls", "wps"];
const SKIPPED_DIRS: &[&str] = &["node_modules", "target", "__pycache__", "dist", "build"];

#[derive(Debug, Clone)]
pub struct LocalRefHit {
    pub folder_index: usize,
    pub path: String,
    pub score: usize,
    pub snippet: String,
}

#[derive(Debug, Clone)]
pub struct LocalRefSlice {
    pub folder_index: usize,
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub total_lines: usize,
    pub truncated: bool,
    pub content: String,
}

/// Searches across user-configured local reference folders.
///
/// When `query` is empty or `"*"`, returns a directory listing of supported files instead.
pub fn search_reference_folders(folders: &[PathBuf], query: &str, limit: usize) -> String {
    if folders.is_empty() {
        return "当前未挂载任何本机参考资料目录。".to_owned();
    }
    let limit = limit.clamp(1, 20);
    let trimmed = query.trim();

    if trimmed.is_empty() || trimmed == "*" {
        return list_reference_files(folders, MAX_LIST_ENTRIES);
    }

    let terms = split_query_terms(trimmed);
    if terms.is_empty() {
        return list_reference_files(folders, MAX_LIST_ENTRIES);
    }

    let mut scanned = 0usize;
    let mut hits: Vec<LocalRefHit> = Vec::new();

    for (folder_index, root) in folders.iter().enumerate() {
        if scanned >= MAX_FILES_SCANNED {
            break;
        }
        let Ok(canonical_root) = canonical_existing_dir(root) else {
            continue;
        };
        for entry in walk_supported_files(&canonical_root) {
            if scanned >= MAX_FILES_SCANNED {
                break;
            }
            scanned += 1;
            let rel_path = normalize_rel_path(&canonical_root, &entry);
            let Some(text) = read_supported_file_text(&entry) else {
                continue;
            };
            if let Some((score, snippet)) = score_and_snippet(&rel_path, &text, &terms) {
                hits.push(LocalRefHit {
                    folder_index,
                    path: rel_path,
                    score,
                    snippet,
                });
            }
        }
    }

    hits.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.folder_index.cmp(&right.folder_index))
            .then_with(|| left.path.cmp(&right.path))
    });
    hits.truncate(limit);

    if hits.is_empty() {
        return format!(
            "在已挂载的 {} 个本地参考目录（共扫描 {scanned} 份文件）中未找到包含“{trimmed}”的材料。\
             可尝试更换关键词，或传 query=\"*\" 列出目录文件清单。",
            folders.len()
        );
    }

    let mut out = format!(
        "在本地参考目录中找到 {} 份匹配材料（共扫描 {scanned} 份；如需查看全文某段，请调用 `read_local_ref(folder_index, path, start_line, end_line)`）：\n",
        hits.len()
    );
    for hit in &hits {
        let _ = writeln!(
            out,
            "\n- [folder_index={} | path=\"{}\"]\n  摘要：{}",
            hit.folder_index, hit.path, hit.snippet
        );
    }
    out
}

/// Reads a single file from a configured reference folder by 1-based line range.
///
/// # Errors
///
/// Returns an error message when the folder index is out of range, the relative path escapes the
/// folder, a symlink is encountered, or the file cannot be read/parsed.
pub fn read_reference_folder_file(
    folders: &[PathBuf],
    folder_index: usize,
    rel_path: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> Result<LocalRefSlice, String> {
    let Some(root) = folders.get(folder_index) else {
        return Err(format!(
            "参考目录编号 {folder_index} 越界，当前共挂载 {} 个目录。",
            folders.len()
        ));
    };
    let canonical_root = canonical_existing_dir(root)
        .map_err(|()| format!("参考目录 {folder_index} 不存在或不可访问。"))?;
    let safe_rel = validate_relative_path(rel_path)?;
    let full_path = canonical_root.join(&safe_rel);
    verify_no_symlink_chain(&canonical_root, &safe_rel)?;

    let canonical_file =
        fs::canonicalize(&full_path).map_err(|_| format!("未找到参考文件 `{rel_path}`。"))?;
    if !canonical_file.starts_with(&canonical_root) {
        return Err("路径越界：禁止访问参考目录之外的文件。".to_owned());
    }
    let meta = fs::symlink_metadata(&canonical_file)
        .map_err(|_| format!("无法读取文件元数据：`{rel_path}`。"))?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err("目标不是常规文件。".to_owned());
    }
    if meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
        return Err("参考文件为空或超过 16 MiB 限制。".to_owned());
    }

    let text = read_supported_file_text(&canonical_file)
        .ok_or_else(|| format!("不支持或无法解析该文件格式：`{rel_path}`。"))?;
    let lines: Vec<&str> = text.lines().collect();
    let total_lines = lines.len();
    if total_lines == 0 {
        return Ok(LocalRefSlice {
            folder_index,
            path: normalize_rel_path(&canonical_root, &canonical_file),
            start_line: 1,
            end_line: 0,
            total_lines: 0,
            truncated: false,
            content: String::new(),
        });
    }

    let start = start_line.unwrap_or(1).max(1).min(total_lines);
    let requested_end = end_line
        .unwrap_or_else(|| start.saturating_add(DEFAULT_READ_LINES - 1))
        .min(start.saturating_add(MAX_READ_LINES - 1))
        .min(total_lines);
    let end = requested_end.max(start);

    let mut content = String::new();
    let mut actual_end = start.saturating_sub(1);
    let mut truncated_by_chars = false;
    for (offset, line) in lines[start - 1..end].iter().enumerate() {
        let next_chars = content.chars().count() + line.chars().count() + 1;
        if next_chars > MAX_READ_CHARS && !content.is_empty() {
            truncated_by_chars = true;
            break;
        }
        if !content.is_empty() {
            content.push('\n');
        }
        content.push_str(line);
        actual_end = start + offset;
    }

    Ok(LocalRefSlice {
        folder_index,
        path: normalize_rel_path(&canonical_root, &canonical_file),
        start_line: start,
        end_line: actual_end,
        total_lines,
        truncated: actual_end < total_lines || truncated_by_chars,
        content,
    })
}

fn list_reference_files(folders: &[PathBuf], max_entries: usize) -> String {
    let mut entries: Vec<(usize, String)> = Vec::new();
    let mut scanned = 0usize;
    for (folder_index, root) in folders.iter().enumerate() {
        if entries.len() >= max_entries || scanned >= MAX_FILES_SCANNED {
            break;
        }
        let Ok(canonical_root) = canonical_existing_dir(root) else {
            continue;
        };
        for file in walk_supported_files(&canonical_root) {
            scanned += 1;
            entries.push((folder_index, normalize_rel_path(&canonical_root, &file)));
            if entries.len() >= max_entries || scanned >= MAX_FILES_SCANNED {
                break;
            }
        }
    }
    if entries.is_empty() {
        return "已挂载的本地参考目录中暂未发现可读的文档文件（支持 md/txt/docx/doc/pdf/ofd/xlsx/xls/wps）。".to_owned();
    }
    let mut out = format!("已挂载本地参考目录文件清单（前 {} 份）：\n", entries.len());
    for (idx, path) in &entries {
        let _ = writeln!(out, "- folder_index={idx} | {path}");
    }
    out
}

fn canonical_existing_dir(root: &Path) -> Result<PathBuf, ()> {
    let meta = fs::symlink_metadata(root).map_err(|_| ())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(());
    }
    fs::canonicalize(root).map_err(|_| ())
}

fn walk_supported_files(canonical_root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let walker = WalkDir::new(canonical_root)
        .follow_links(false)
        .max_depth(6)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().is_symlink() {
                return false;
            }
            let name = entry.file_name().to_string_lossy();
            if name.starts_with('.') {
                return false;
            }
            if entry.file_type().is_dir() && SKIPPED_DIRS.contains(&name.as_ref()) {
                return false;
            }
            true
        });

    for entry in walker.flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !is_supported_extension(path) {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.len() > 0
            && meta.len() <= MAX_FILE_BYTES
        {
            files.push(path.to_path_buf());
        }
    }
    files.sort();
    files
}

fn file_extension_lower(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn is_supported_extension(path: &Path) -> bool {
    let ext = file_extension_lower(path);
    TEXT_EXTENSIONS.contains(&ext.as_str()) || BINARY_EXTENSIONS.contains(&ext.as_str())
}

fn read_supported_file_text(path: &Path) -> Option<String> {
    let ext = file_extension_lower(path);
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let raw = if TEXT_EXTENSIONS.contains(&ext.as_str()) {
        decode_text_bytes(&bytes)
    } else if BINARY_EXTENSIONS.contains(&ext.as_str()) {
        let name = path.file_name()?.to_str()?;
        extract_reference_text(name, &bytes).ok()?
    } else {
        return None;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(raw.chars().take(MAX_EXTRACTED_CHARS).collect())
}

fn decode_text_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] == 0xfe {
        return encoding_rs::UTF_16LE.decode(&bytes[2..]).0.into_owned();
    }
    if bytes.len() >= 2 && bytes[0] == 0xfe && bytes[1] == 0xff {
        return encoding_rs::UTF_16BE.decode(&bytes[2..]).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::GB18030.decode(bytes).0.into_owned(),
    }
}

fn normalize_rel_path(root: &Path, full: &Path) -> String {
    full.strip_prefix(root)
        .unwrap_or(full)
        .to_string_lossy()
        .replace('\\', "/")
}

fn validate_relative_path(raw: &str) -> Result<PathBuf, String> {
    let cleaned = raw.trim().replace('\\', "/");
    if cleaned.is_empty() || cleaned.len() > 512 || cleaned.chars().any(char::is_control) {
        return Err("参考文件路径格式无效。".to_owned());
    }
    let path = Path::new(&cleaned);
    if path.is_absolute() {
        return Err("只允许使用相对于参考目录的路径。".to_owned());
    }
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("路径包含非法穿越段（..），已拒绝访问。".to_owned());
            }
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err("参考文件路径为空。".to_owned());
    }
    Ok(normalized)
}

fn verify_no_symlink_chain(root: &Path, rel: &Path) -> Result<(), String> {
    let mut current = root.to_path_buf();
    for component in rel.components() {
        if let Component::Normal(part) = component {
            current.push(part);
            let meta =
                fs::symlink_metadata(&current).map_err(|_| "目标参考文件不存在。".to_owned())?;
            if meta.file_type().is_symlink() {
                return Err("安全限制：禁止通过符号链接读取参考目录外的文件。".to_owned());
            }
        }
    }
    Ok(())
}

fn split_query_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = query
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | ';' | '；'))
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if terms.is_empty() && !query.trim().is_empty() {
        terms.push(query.trim().to_lowercase());
    }
    terms.sort();
    terms.dedup();
    terms
}

fn score_and_snippet(rel_path: &str, text: &str, terms: &[String]) -> Option<(usize, String)> {
    let path_lower = rel_path.to_lowercase();
    let text_lower = text.to_lowercase();
    let mut score = 0usize;
    let mut matched_terms = 0usize;
    let mut first_hit_byte: Option<usize> = None;

    for term in terms {
        let mut hit_this_term = false;
        if path_lower.contains(term) {
            score += 6;
            hit_this_term = true;
        }
        let body_matches = text_lower.matches(term).count();
        if body_matches > 0 {
            score += body_matches.min(20);
            hit_this_term = true;
            if first_hit_byte.is_none() {
                first_hit_byte = text_lower.find(term);
            }
        }
        if hit_this_term {
            matched_terms += 1;
        }
    }

    if score == 0 {
        return None;
    }
    // Boost files that cover multiple query terms.
    score += matched_terms.saturating_sub(1) * 8;

    let snippet = extract_snippet(text, first_hit_byte);
    Some((score, snippet))
}

fn extract_snippet(text: &str, byte_pos: Option<usize>) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let anchor_char = byte_pos.map_or(0, |bp| {
        let mut seen_bytes = 0usize;
        let mut idx = 0usize;
        for ch in text.chars() {
            if seen_bytes >= bp {
                break;
            }
            seen_bytes += ch.len_utf8();
            idx += 1;
        }
        idx
    });
    let start = anchor_char.saturating_sub(SNIPPET_RADIUS_CHARS);
    let end = (anchor_char + SNIPPET_RADIUS_CHARS + 60).min(chars.len());
    let raw: String = chars[start..end].iter().collect();
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < chars.len() { "…" } else { "" };
    format!("{prefix}{compact}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use odoc_export::write_docx;
    use odoc_model::ODoc;

    #[test]
    fn searches_markdown_gb18030_and_docx_in_local_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sub = dir.path().join("基层材料");
        fs::create_dir_all(&sub).expect("mkdir");
        fs::write(
            sub.join("老旧小区改造台账.md"),
            "# 改造进展\n2026年全区完成28个老旧小区管网改造，引入红管家物业覆盖率达94%。\n",
        )
        .expect("write md");

        // GB18030-encoded txt
        let (encoded, _, _) =
            encoding_rs::GB18030.encode("防汛值班制度：坚持24小时领导带班与险情速报。\n");
        fs::write(sub.join("防汛制度.txt"), encoded.as_ref()).expect("write gbk");

        // Real DOCX file
        let mut doc = ODoc::empty();
        doc.body.title.text = "社区养老助餐情况汇报".to_owned();
        odoc_model::apply_markdown(
            &mut doc,
            None,
            "全区已建成15个长者食堂，日均服务老年人1200人次。",
        );
        let docx_bytes = write_docx(&doc).expect("write docx");
        fs::write(sub.join("长者食堂汇报.docx"), docx_bytes).expect("save docx");

        let folders = vec![dir.path().to_path_buf()];

        // Wildcard listing
        let listing = search_reference_folders(&folders, "*", 10);
        assert!(listing.contains("老旧小区改造台账.md"));
        assert!(listing.contains("防汛制度.txt"));
        assert!(listing.contains("长者食堂汇报.docx"));

        // Multi-term search in markdown
        let md_hits = search_reference_folders(&folders, "红管家 管网改造", 5);
        assert!(md_hits.contains("老旧小区改造台账.md"));
        assert!(md_hits.contains("94%"));

        // Search inside real DOCX
        let docx_hits = search_reference_folders(&folders, "长者食堂", 5);
        assert!(docx_hits.contains("长者食堂汇报.docx"));
        assert!(docx_hits.contains("1200人次"));

        // Search inside GB18030 txt
        let gbk_hits = search_reference_folders(&folders, "险情速报", 5);
        assert!(gbk_hits.contains("防汛制度.txt"));

        // Line-sliced read
        let slice = read_reference_folder_file(
            &folders,
            0,
            "基层材料/老旧小区改造台账.md",
            Some(1),
            Some(2),
        )
        .expect("slice should load");
        assert!(slice.content.contains("改造进展"));
        assert!(slice.content.contains("红管家"));
    }

    #[test]
    fn blocks_path_traversal_outside_reference_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folders = vec![dir.path().to_path_buf()];
        let err = read_reference_folder_file(&folders, 0, "../secret.txt", None, None)
            .expect_err("traversal must be rejected");
        assert!(err.contains("穿越") || err.contains("越界"));
    }
}
