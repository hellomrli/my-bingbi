# 秉笔 2.0 架构说明

秉笔 2.0 是 **SKILL.md 驱动的对话式公文写作桌面端 + GB/T 9704 排版导出内核**，由 React + TypeScript 前端与 Rust Cargo Workspace（7 个 crate + Tauri 壳）组成。

## 模块分层

```text
前端  React + TypeScript + Zustand
  ├─ ChatPanel        空白起步 / 左栏多轮对话 / 参考文件拖拽 / 工具轨迹
  ├─ DocumentCanvas   右栏连续编辑 / 【待补】跳转定位 / GB/T 9704 红头预览
  ├─ CheckupDrawer    量化参数仪表盘 / 硬冲突提醒 / 一键请 AI 按体检优化
  └─ SettingsDialog   模型服务 / 技能与本地参考目录 / 模板与常规设置
       │  Tauri IPC & Streaming Channel
内核  Rust · Cargo Workspace (src-tauri/)
  ├─ odoc-model   公文 AST（ODoc）与 Markdown/纯文本双向转换
  ├─ odoc-skill   标准 SKILL.md 发现、YAML frontmatter 解析、防穿越读取与脚本白名单
  ├─ odoc-llm     OpenAI 兼容 / Anthropic / Ollama 三协议流式对话与 Tool Calling
  ├─ odoc-lint    纯 Rust 原生公文量化参数体检（等价 check_params.py）+ 占位符/错别字扫描
  ├─ odoc-engine  WritingAgent 异步工具循环 + 本地参考文件夹只读沙箱检索
  ├─ odoc-export  GB/T 9704-2012 DOCX 生成、机关红头模板套打、内置 Typst PDF 与多格式提取
  └─ odoc-store   SQLite（文档 / 版本历史 / 对话记录 / 应用设置）+ 系统 Keyring 密钥存储
```

## 写作执行流

1. 用户在左侧输入需求（可拖入单份参考文件，或预先在设置中挂载本机参考资料目录）。
2. `WritingAgent` 将已激活的 `SKILL.md` 摘要、当前正文快照与挂载目录清单注入系统提示，启动异步 Tool-Calling 循环（最多 14 轮，老旧不支持 tools 的模型自动降级为纯文本直出）。
3. Agent 按需渐进读取对应技能的 `SKILL.md`、参数、骨架章节与范文，必要时用 `search_local_refs` / `read_local_ref` 查阅本机参考目录，然后调用 `update_draft` 实时写入右侧文稿画布并自动触发 `check_gongwen_params` 体检。
4. 每次修改正文都会在 SQLite 自动留存可对比、可恢复的历史版本；正文导出 DOCX / PDF 永不阻断，存在未填 `【待补】` 时仅弹温和提醒。

## 本地安全与密级边界

- **本地存储**：文档、版本、对话与非敏感设置存于本机 SQLite，API Key 存于系统 Keyring。
- **密级保护**：文稿或参考材料标记为“秘密 / 机密”时，内核强制阻断一切远程云端模型，只允许本机 Ollama 等本地服务。
- **沙箱边界**：技能文件读取与本地参考目录检索均校验路径规范化并拒绝符号链接与 `..` 路径穿越；参考资料与技能文本均明确标识为不可信内容边界。
