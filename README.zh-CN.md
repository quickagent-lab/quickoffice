<h1 align="center">QuickOffice</h1>

<p align="center">
  <strong>纯 Rust、零 MS Office、零 LibreOffice、零 Python 的 AI 全能办公文档引擎</strong><br/>
  让 Claude Code、Cursor、Codex、Trae、DeepSeek 等任意 AI Agent 用单个本地二进制文件直接读写、排版并生成原生 <strong>Word（<code>.docx</code>）</strong>、<strong>Excel（<code>.xlsx</code>）</strong>、<strong>PPT（<code>.pptx</code>，支持 SVG 直编原生可编辑幻灯片）</strong> 与 <strong>PDF（<code>.pdf</code>）</strong>。
</p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="README.zh-CN.md"><strong>简体中文</strong></a> ·
  <a href="skills/quickoffice/SKILL.md">AI 办公指南</a> ·
  <a href="examples/">JS 跨文档示例</a> ·
  <a href="https://github.com/quickagent-lab/quickagent">QuickAgent 桌面端</a>
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-100%25%20原生实现-orange?logo=rust">
  <img alt="Zero LibreOffice" src="https://img.shields.io/badge/Office%20%2F%20LibreOffice-零依赖-10b981">
  <img alt="Formats" src="https://img.shields.io/badge/格式-DOCX%20%C2%B7%20XLSX%20%C2%B7%20PPTX%20%C2%B7%20PDF-6366f1">
  <img alt="MCP" src="https://img.shields.io/badge/协议-MCP%20%2B%20CLI%20%2B%20JS--VM-0ea5b7">
  <img alt="License" src="https://img.shields.io/badge/License-Apache--2.0-blue">
</p>

---

### 底层引擎直驱 QuickAgent 原生桌面四大办公工作台

| Word 文档工作台（`.docx` · 上下文表格栏 + Typst 导出 PDF） | Excel 表格工作台（`.xlsx` · 格式刷 / 实时公式 / 条件色阶） |
| :---: | :---: |
| ![Word 文档工作台](assets/showcase/word_studio.png) | ![Excel 表格工作台](assets/showcase/excel_studio.png) |
| **PPT 演示工作台（`.pptx` · 参考线 / 格式刷 / SVG 直编）** | **PDF 阅读与批注工作台（`.pdf` · 单页/连续/双页/护眼）** |
| ![PPT 演示工作台](assets/showcase/ppt_studio.png) | ![PDF 阅读与批注工作台](assets/showcase/pdf_studio.png) |

---

## 为什么做 QuickOffice？

传统让 AI 处理办公文档痛点满满：要么要求装 1GB+ LibreOffice / MS Office，要么靠脆弱的 Python 脚本写崩样式表格，要么只吐一堆 Markdown 让人手动重新排版。

**QuickOffice** 把 4 套自研纯 Rust 办公引擎 + 嵌入式 JS-VM 打包进**单个零依赖二进制**：

- **Word（`.docx` + Typst/XeLaTeX 排版 PDF）**：大纲读取、块级精准替换/插删、单元格 `valign` 垂直对齐、小表防跨页 / 长表自动重复表头、正文流动态 `toc` 目录块、页眉页脚水印，支持 **`word__export_typeset_pdf`** ~0.3s 极速输出印刷级 PDF。
- **Excel（`.xlsx`）**：多表检视、区域读写、**实时公式重算**、单元格样式、排序、向下填充、自动列宽、行列与工作表管理。
- **PowerPoint（`.pptx`）**：独门绝技 **SVG 直编译为 100% 原生可编辑 PPTX（`ppt__compose_svg`）**——AI 写矢量卡片/图表/时间轴 SVG，直接生成可在 PowerPoint / WPS 里任意拖拽改字的原生形状与文本框（绝非死图片！），同时支持逐页增删改、表格与主题切换。
- **PDF（`.pdf`）**：纯 Rust 检视、分页提取、全文检索、合并、拆分、删页旋转、批注、水印、页码与元数据编辑。
- **内置 Rust JS-VM（`quickoffice_run_js`）**：AI 写一段 JS 同时操作 `word.*`、`excel.*`、`ppt.*`、`pdf.*`，**1 轮工具调用**跑完「读 Excel → 算汇总 → 出 Word 报告 + SVG 编译原生 PPTX」，省 90% Token！

---

## 构建与安装（纯 Rust 零外部依赖）

### 通过 Cargo 一键源码安装（推荐）
```bash
cargo install --git https://github.com/quickagent-lab/quickoffice.git quickoffice
```

### 或克隆仓库本地构建
```bash
git clone https://github.com/quickagent-lab/quickoffice.git
cd quickoffice
cargo build --release --bin quickoffice
# 产物路径：target/release/quickoffice（Windows 为 target/release/quickoffice.exe）
```

---

## 一键接入主流 AI 客户端

仓库已内置 `.claude-plugin/`、`.cursor-plugin/`、`.codex-plugin/`、`.agents/plugins/` 与 `.trae/mcp.json`：

- **Claude Code**：
  ```bash
  claude mcp add quickoffice -- quickoffice mcp
  ```
- **Cursor / Trae / Windsurf / Cline / Antigravity**：
  ```json
  {
    "mcpServers": {
      "quickoffice": {
        "command": "quickoffice",
        "args": ["mcp"]
      }
    }
  }
  ```
- **OpenAI Codex（`~/.codex/config.toml`）**：
  ```toml
  [mcp_servers.quickoffice]
  command = "quickoffice"
  args = ["mcp"]
  ```

---

## 命令行快速体验

```bash
# 1 条命令在内置 JS-VM 中同时生成 FY2026 Excel + Word 报告 + SVG 编译原生 PPTX
quickoffice run examples/quarterly_pack.js --workspace ./out

# 检视任意 .docx / .xlsx / .pptx / .pdf 结构
quickoffice inspect out/FY2026_Deck.pptx --workspace .

# 直接调用任意单个工具（如合并 PDF）
quickoffice call pdf__merge '{"paths":["a.pdf","b.pdf"],"output_path":"merged.pdf"}'
```

---

## 需要实时可视化交互编辑？

QuickOffice 抽离自原生纯 Rust AI 桌面工作台 [**QuickAgent**](https://github.com/quickagent-lab/quickagent)（零 Electron）。用 `quickoffice` 生成的任何 Word / Excel / PPT / PDF 文档，都可以直接在 **QuickAgent 桌面端**打开，边预览边与 AI 实时协同修改。

---

## 开源协议

基于 [Apache License 2.0](LICENSE) 开源。
