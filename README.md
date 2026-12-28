<h1 align="center">QuickOffice</h1>

<p align="center">
  <strong>Pure-Rust, Zero-Office / Zero-LibreOffice / Zero-Python AI Document Engine</strong><br/>
  Let Claude Code, Cursor, Codex, Trae, DeepSeek, or any MCP agent read, edit, format, and generate native <strong>Word (<code>.docx</code>)</strong>, <strong>Excel (<code>.xlsx</code>)</strong>, <strong>PowerPoint (<code>.pptx</code>, with SVG-to-PPTX)</strong>, and <strong>PDF (<code>.pdf</code>)</strong> files — in a single native binary.
</p>

<p align="center">
  <a href="README.md"><strong>English</strong></a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="skills/quickoffice/SKILL.md">AI Office Playbook</a> ·
  <a href="examples/">JS Examples</a> ·
  <a href="https://github.com/quickagent-lab/quickagent">QuickAgent Desktop</a>
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-100%25%20Pure%20Native-orange?logo=rust">
  <img alt="Zero LibreOffice" src="https://img.shields.io/badge/LibreOffice%20%2F%20Python-Zero%20Dependency-10b981">
  <img alt="Formats" src="https://img.shields.io/badge/Formats-DOCX%20%C2%B7%20XLSX%20%C2%B7%20PPTX%20%C2%B7%20PDF-6366f1">
  <img alt="MCP" src="https://img.shields.io/badge/Protocol-MCP%20%2B%20CLI%20%2B%20JS--VM-0ea5b7">
  <img alt="License" src="https://img.shields.io/badge/License-Apache--2.0-blue">
</p>

---

### Pure-Rust Document Engines Powering QuickAgent's Native Visual Studios

| Word Studio (`.docx` · `rust-docx` + Typst PDF) | Excel Studio (`.xlsx` · `excel-editor-engine`) |
| :---: | :---: |
| ![Word Studio](assets/showcase/word_studio.png) | ![Excel Studio](assets/showcase/excel_studio.png) |
| **PowerPoint Studio (`.pptx` · `rust-pptx` + SVG Compiler)** | **PDF Studio (`.pdf` · `rust-pdf` · Eye-Care & Multi-View)** |
| ![PowerPoint Studio](assets/showcase/ppt_studio.png) | ![PDF Studio](assets/showcase/pdf_studio.png) |

---

## Why QuickOffice?

Most AI "office" integrations either require installing 1 GB+ of LibreOffice / MS Office, break formatting with fragile Python scripts (`python-docx` / `openpyxl` / `python-pptx`), or output dead Markdown that humans still have to reformat by hand.

**QuickOffice** packs four pure-Rust native document engines + a resumable JS-VM into **one zero-dependency binary**:

| Capability | Traditional Python / LibreOffice Scripts | **QuickOffice (Pure Rust)** |
| --- | --- | --- |
| **Runtime Dependencies** | Python + venv + LibreOffice + fragile COM/UNO bridges | **Single native binary** (Windows / macOS / Linux), zero Python, zero Office/LibreOffice |
| **Word (`.docx` + PDF)** | Overwrites whole file, destroys styles/tables/comments | **Surgical block & table editing + Typst/XeLaTeX PDF export (`word__export_typeset_pdf`)**: cell `valign`, `keepTogether` cross-page header repeat, dynamic `toc` blocks, headers/footers/watermarks, comments & images |
| **Excel (`.xlsx`)** | Separate read/write hacks, stale formula caches | **Live formula recalculation**, range read/write, styling, sorting, fill-down, search/replace, auto-fit columns, multi-sheet ops |
| **PowerPoint (`.pptx`)** | Ugly default boxes or uneditable raster PNG slides | **Signature SVG → Native Editable PPTX compiler (`ppt__compose_svg`)** + full shape/table/theme/slide editing |
| **PDF (`.pdf`)** | Heavy external tools (`pdftk` / `poppler` / `ghostscript`) | **Pure-Rust inspect, text search, merge, split, rotate/delete, annotations, watermarks, page numbers & metadata** |
| **Cross-Document Pipelines** | 25+ back-and-forth LLM calls across 4 separate MCP servers | **Embedded Rust JS-VM (`quickoffice_run_js`)**: read Excel → compute KPIs → build Word + PPTX + PDF in **1 turn** |

---

## Build & Install (Pure Rust, Zero External Dependencies)

### Install with Cargo (Recommended)
```bash
cargo install --git https://github.com/quickagent-lab/quickoffice.git quickoffice
```

### Or Clone & Build Locally
```bash
git clone https://github.com/quickagent-lab/quickoffice.git
cd quickoffice
cargo build --release --bin quickoffice
# Binary output: target/release/quickoffice (or target/release/quickoffice.exe on Windows)
```

---

## Plug Into Your AI Agent

QuickOffice ships native plugin manifests for **Claude Code**, **Cursor**, **OpenAI Codex**, **Trae**, and **Antigravity** (`.claude-plugin`, `.cursor-plugin`, `.codex-plugin`, `.agents/plugins`, `.trae/mcp.json`).

### Claude Code
```bash
claude mcp add quickoffice -- quickoffice mcp
```

### Cursor / Trae / Windsurf / Cline / Antigravity (`mcp.json`)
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

### OpenAI Codex (`~/.codex/config.toml`)
```toml
[mcp_servers.quickoffice]
command = "quickoffice"
args = ["mcp"]
```

---

## 1-Turn Cross-Document Automation via Embedded JS-VM

With **`quickoffice_run_js`**, your AI can read an Excel sheet, compute metrics, write a formatted Word report, and compile an SVG presentation into a **native editable `.pptx`** in a single tool call:

```js
// 1. Read live Excel data (formulas auto-recalculated!)
const sheet = excel.read_range({ path: "FY2026_Financials.xlsx", sheet: "Summary", range: "A1:D6" });

// 2. Write a native Word report
word.create_docx({
  path: "FY2026_Report.docx",
  title: "FY2026 Financial Summary",
  blocks: [
    { id: "h1", type: "heading", level: 1, runs: [{ text: "FY2026 Financial Summary" }] },
    { id: "p1", type: "paragraph", runs: [{ text: "All tables reconciled directly from FY2026_Financials.xlsx." }] }
  ]
});

// 3. Compile SVG directly into native editable PowerPoint shapes & text!
ppt.compose_svg({
  path: "FY2026_Deck.pptx",
  mode: "create",
  slides: [{
    svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect x="0" y="0" width="1280" height="720" fill="#0f172a"/><text x="80" y="160" font-size="48" font-weight="bold" fill="#f8fafc">FY2026 Review</text></svg>'
  }]
});
```

---

## CLI Usage

```bash
# Run a cross-document JS pipeline (generates .xlsx + .docx + .pptx in < 50ms)
quickoffice run examples/quarterly_pack.js --workspace ./out

# Inspect any .docx, .xlsx, .pptx, or .pdf as structured JSON
quickoffice inspect out/FY2026_Deck.pptx --workspace .

# Call any of the 50+ office tools directly from shell/CI
quickoffice call pdf__merge '{"paths":["a.pdf","b.pdf"],"output_path":"merged.pdf"}'
```

---

## Need Live Visual Document Editing?

QuickOffice is extracted directly from [**QuickAgent**](https://github.com/quickagent-lab/quickagent) — our pure-Rust, zero-Electron AI-native desktop workspace. Open any `.docx`, `.xlsx`, `.pptx`, or `.pdf` in **QuickAgent Desktop** for real-time visual co-editing side-by-side with AI agents.

---

## License

Licensed under the [Apache License 2.0](LICENSE).
