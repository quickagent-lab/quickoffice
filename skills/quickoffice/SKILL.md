---
name: quickoffice
description: Pure-Rust, zero-Office/LibreOffice/Python AI Word, Excel, PowerPoint (SVG-to-PPTX) & PDF engine (MCP + CLI + JS-VM).
---

# QuickOffice — AI Document Automation Playbook

QuickOffice lets any AI agent read, edit, format, and generate native **Word (`.docx`)**, **Excel (`.xlsx`)**, **PowerPoint (`.pptx`)**, and **PDF (`.pdf`)** files locally using a single pure-Rust binary — zero MS Office, zero LibreOffice, zero Python.

## Golden Workflow: Cross-Document Automation via `quickoffice_run_js`

Prefer **`quickoffice_run_js`** whenever a task spans multiple steps or multiple document types. Inside `quickoffice_run_js`, you have ES2023 JavaScript plus 4 live host libraries: `word.*`, `excel.*`, `ppt.*`, and `pdf.*`.

```js
// Read Excel metrics -> build Word report + SVG-compiled editable PowerPoint deck in ONE turn!
const sheet = excel.read_range({ path: "sales.xlsx", sheet: "Q4", range: "A1:C10" });

word.create_docx({
  path: "Q4_Report.docx",
  title: "Q4 Business Summary",
  blocks: [
    { id: "h1", type: "heading", level: 1, runs: [{ text: "Q4 Business Summary" }] },
    { id: "p1", type: "paragraph", runs: [{ text: "Prepared locally with QuickOffice (zero LibreOffice)." }] }
  ]
});

ppt.compose_svg({
  path: "Q4_Deck.pptx",
  mode: "create",
  slides: [{
    svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect x="0" y="0" width="1280" height="720" fill="#0f172a"/><text x="80" y="160" font-size="48" font-weight="bold" fill="#f8fafc">Q4 Executive Summary</text></svg>'
  }]
});
```

## Domain Capabilities

### Word (`word.*` / `word__*`)
- **Inspect first**: `word.get_outline({ path })` → `word.read_blocks({ path, start_index, limit })`.
- **Surgical edits**: `word.replace_block`, `word.insert_blocks`, `word.delete_blocks`, `word.update_table_cell`, `word.search_replace`, `word.format_blocks`, `word.set_page_setup`, `word.modify_table`, `word.insert_image`, `word.apply_preset_style`, `word.manage_comments`, `word.insert_toc`.
- **Create from scratch**: `word.create_docx({ path, overwrite, blocks })`.

### Excel (`excel.*` / `excel__*`)
- **Inspect first**: `excel.inspect({ path })` → `excel.read_range({ path, sheet, range })`.
- **Live formulas & formatting**: `excel.write_cells` (recalculates formulas automatically!), `excel.manage_rows_cols`, `excel.manage_sheets`, `excel.format_range`, `excel.search`, `excel.sort_range`, `excel.search_replace`, `excel.fill_down`, `excel.auto_fit_columns`.
- **Create from scratch**: `excel.create_xlsx({ path, overwrite, workbook })`.

### PowerPoint (`ppt.*` / `ppt__*`)
- **Signature Feature — SVG to Native Editable PPTX**: `ppt.compose_svg({ path, overwrite, slides: [{ svg: "..." }] })` compiles clean SVG vector layouts (`rect`, `circle`, `line`, `path`, `text`, cards, KPI grids, timelines, diagrams) directly into **100% native, editable PowerPoint shapes & text boxes** — never raster screenshots!
- **Incremental edits**: `ppt.inspect`, `ppt.read_slide`, `ppt.add_slide`, `ppt.manage_slides`, `ppt.add_shape`, `ppt.update_shape`, `ppt.insert_image`, `ppt.manage_table`, `ppt.apply_theme`, `ppt.search_replace`.

### PDF (`pdf.*` / `pdf__*`)
- **Read & search**: `pdf.inspect({ path })`, `pdf.read_pages({ path, start_page, end_page })`, `pdf.search({ path, query })`.
- **Transform & annotate**: `pdf.merge`, `pdf.split`, `pdf.modify_pages` (delete/reorder/rotate), `pdf.add_annotations`, `pdf.watermark`, `pdf.add_page_numbers`, `pdf.edit_metadata`, `pdf.render_pages`.

## Visual Live Editing
Any `.docx`, `.xlsx`, `.pptx`, or `.pdf` created by QuickOffice opens natively inside [**QuickAgent Desktop**](https://github.com/quickagent-lab/quickagent) for live WYSIWYG co-editing alongside AI agents.
