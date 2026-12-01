# 写作技能（SKILL.md）与本地参考目录指南

秉笔 2.0 全面采用标准的 **`SKILL.md` 目录规范**，不再需要定制清单或固定流水线绑定。

## 一、技能目录规范

任意包含 `SKILL.md` 的文件夹都可直接导入：

```text
my-skill/
├── SKILL.md          # 必填：YAML frontmatter (name, description) + 写作工作流指引
├── 参数卡.md          # 可选：支持任意中文/英文 Markdown 与子目录
├── references/       # 可选：参考资料与范文，由 Agent 按行或按章节按需读取
└── scripts/          # 可选：Python 脚本（默认关闭执行，可在设置中手动开启白名单）
```

### 渐进式按需读取

Agent 不会一次性把整个技能目录塞入上下文，而是通过沙箱工具按需调取：

- `list_skill_files(skill_id, subdir?)`：查看目录文件列表；
- `read_skill_file(skill_id, path, start_line?, end_line?)`：按 1-based 行切片读取；
- `read_skill_section(skill_id, path, heading)`：按 Markdown 标题关键词精确截取单个章节。

## 二、兼容 `lieflat-gongwen`

1. 将 [lieflat-gongwen](https://github.com/larashero3-dotcom/lieflat-gongwen) 克隆或下载解压到本机任意目录。
2. 在秉笔中打开 **设置 → 技能与参考**，点击 **选择文件夹导入** 并选中 `lieflat-gongwen` 根目录（或粘贴路径后点「路径导入」）。
3. 无需安装 Python：秉笔已在 `odoc-lint` 中用 Rust 原生完整实现了等价于 `scripts/check_params.py` 的 7 文体参数体检引擎，毫秒级实时运行并与官方脚本数值保持一致。

> **许可提示**：`lieflat-gongwen` 采用 `PolyForm Noncommercial 1.0.0`（非商业使用）许可。秉笔主程序保持 MIT 许可，仅内置轻量法定公文技能（`skills/statutory-gongwen`），不随安装包分发第三方非商用语料。

## 三、本机参考资料目录

在 **设置 → 技能与参考 → 本机参考资料目录** 中，点击 **添加参考目录** 可挂载本单位常用的历史文稿、制度汇编或数据台账文件夹：

- 支持格式：`.md` / `.txt` / `.csv` / `.json` / `.yaml`（自动识别 UTF-8 / UTF-16 / GB18030）与 `.docx` / `.doc` / `.pdf` / `.ofd` / `.xlsx` / `.xls` / `.wps`；
- 只读安全：自动忽略 `.git` / 隐藏目录 / 符号链接，严禁路径穿越；
- 按需检索：未挂载目录时不占用任何模型上下文，挂载后 Agent 可通过 `search_local_refs` 与 `read_local_ref` 精准检索并引用本机材料。
