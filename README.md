# 秉笔 2.0 · my-bingbi

**说出需求就能写文的中文公文写作台**——原生兼容 `SKILL.md` 写作技能（开箱兼容 [lieflat-gongwen](https://github.com/larashero3-dotcom/lieflat-gongwen)），内置法定公文规范、本机参考资料目录按需检索与 GB/T 9704-2012 Word / PDF 一键排版导出。

## 2.0 核心特性

- **双栏对话式写作**：去掉多步表单与 10 步刚性流水线。在左侧提出需求、拖入参考材料（PDF / OFD / DOC / DOCX / XLSX / WPS / TXT / MD），右侧实时成稿、整篇连续编辑与红头预览。
- **两种写作节奏一键切换**：
  - **先出骨架**（默认，贴合 `lieflat-gongwen`）：先给标题与分层骨架，点击「确认骨架，开始成稿」再展开正文；
  - **直接成稿**：提完需求一步出全文，不满意继续对话改稿。
- **原生兼容 Agent Skills（`SKILL.md`）**：
  - 由 Rust `odoc-skill` 直接发现并渐进式按需读取任意 `SKILL.md` 技能目录（支持中文路径、按章节切片、防路径穿越安全沙箱）；
  - 内置 `skills/statutory-gongwen` 覆盖法定公文（通知、请示、报告、批复、函、纪要、决定）；
  - 在 **设置 → 技能与参考** 点击 **选择文件夹导入** 即可一键导入本机 `lieflat-gongwen` 目录并立即生效。
- **本机参考资料目录按需检索**：
  - 无需配置 Obsidian / FNS / MCP 等重型知识库，直接在设置中挂载一个或多个本机资料文件夹，Agent 写稿时可按关键词只读检索并分段查阅其中的 Word / PDF / OFD / Excel / WPS / Markdown 材料。
- **零依赖原生体检，永不阻断导出**：
  - Rust 原生内置等价于 `lieflat-gongwen/scripts/check_params.py` 的参数体检引擎（硬冲突、12 项语料区间仪表盘、重心分布、标点修辞、避坑词与错别字）；
  - 使用 `【待补：xx】` / `【示意·待核】` / `【待核对原文】` 占位并支持顶部一键跳转填空，导出前仅温和提醒，永不锁死导出。
- **GB/T 9704 排版导出与本地保密**：
  - `odoc-export` 纯 Rust 生成标准 GB/T 9704-2012 `.docx`、套打本单位机关红头 Word 模板、内置 Typst PDF 渲染；
  - 保留本地 Ollama 密级隔离与系统密钥链（Keyring）凭据保护。

## 如何接入 `lieflat-gongwen`

1. 将 [lieflat-gongwen](https://github.com/larashero3-dotcom/lieflat-gongwen) 下载或克隆到本机任意目录（注意其非商用许可 `PolyForm Noncommercial 1.0.0`，商业用途请向原作者购买授权）。
2. 打开秉笔 → 点击右上角 **设置 → 技能与参考**。
3. 点击 **选择文件夹导入**，选中本机 `lieflat-gongwen` 目录（或直接粘贴路径导入）。
4. 回到写作台直接提需求即可，Agent 会自动按需读取 `SKILL.md`、`参数卡.md`、对应文种结构模板与范文。

## 延伸文档

- [系统架构说明](docs/architecture.md)
- [写作技能（SKILL.md）与本地参考目录指南](docs/skills.md)

## 本地开发

```bash
# 安装前端依赖并检查
npm install
npm run check
npm run build

# 运行 Rust 后端全量测试
cd src-tauri
cargo test --workspace

# 启动 Tauri 桌面应用
npm run tauri dev
```
