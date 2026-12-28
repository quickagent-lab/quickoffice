//! Embedded resumable Rust JS-VM (`qa-agent-vm`) runner for cross-document Office orchestration.
//!
//! Exposes `word.*`, `excel.*`, `ppt.*`, and `pdf.*` libraries inside ES2023 JavaScript so
//! AI agents can read Excel sheets, compute KPIs, generate formatted Word reports, compile
//! SVG decks into native editable PPTX slides, and inspect/merge/watermark PDFs in ONE turn.

use crate::dispatch::call_office_tool;
use anyhow::{Result, bail};
use qa_agent_vm::{Runtime, State, libraries::Libraries, runtime::ActionKind};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

pub struct JsRunOutcome {
    pub value: Value,
    pub logs: Vec<String>,
    pub tool_calls: usize,
}

fn office_libraries() -> Libraries {
    let mut libs = Libraries::new();
    libs.insert(
        "word".into(),
        BTreeMap::from([
            ("get_outline".into(), "word__get_outline".into()),
            ("read_blocks".into(), "word__read_blocks".into()),
            ("replace_block".into(), "word__replace_block".into()),
            ("insert_blocks".into(), "word__insert_blocks".into()),
            ("delete_blocks".into(), "word__delete_blocks".into()),
            ("update_table_cell".into(), "word__update_table_cell".into()),
            ("search_replace".into(), "word__search_replace".into()),
            ("create_docx".into(), "word__create_docx".into()),
            ("format_blocks".into(), "word__format_blocks".into()),
            ("set_page_setup".into(), "word__set_page_setup".into()),
            ("modify_table".into(), "word__modify_table".into()),
            ("insert_image".into(), "word__insert_image".into()),
            ("apply_preset_style".into(), "word__apply_preset_style".into()),
            ("manage_comments".into(), "word__manage_comments".into()),
            ("insert_toc".into(), "word__insert_toc".into()),
            ("export_typeset_pdf".into(), "word__export_typeset_pdf".into()),
        ]),
    );
    libs.insert(
        "excel".into(),
        BTreeMap::from([
            ("inspect".into(), "excel__inspect".into()),
            ("read_range".into(), "excel__read_range".into()),
            ("write_cells".into(), "excel__write_cells".into()),
            ("manage_rows_cols".into(), "excel__manage_rows_cols".into()),
            ("manage_sheets".into(), "excel__manage_sheets".into()),
            ("format_range".into(), "excel__format_range".into()),
            ("search".into(), "excel__search".into()),
            ("create_xlsx".into(), "excel__create_xlsx".into()),
            ("sort_range".into(), "excel__sort_range".into()),
            ("search_replace".into(), "excel__search_replace".into()),
            ("fill_down".into(), "excel__fill_down".into()),
            ("auto_fit_columns".into(), "excel__auto_fit_columns".into()),
        ]),
    );
    libs.insert(
        "ppt".into(),
        BTreeMap::from([
            ("inspect".into(), "ppt__inspect".into()),
            ("read_slide".into(), "ppt__read_slide".into()),
            ("create_pptx".into(), "ppt__create_pptx".into()),
            ("add_slide".into(), "ppt__add_slide".into()),
            ("manage_slides".into(), "ppt__manage_slides".into()),
            ("add_shape".into(), "ppt__add_shape".into()),
            ("update_shape".into(), "ppt__update_shape".into()),
            ("insert_image".into(), "ppt__insert_image".into()),
            ("manage_table".into(), "ppt__manage_table".into()),
            ("apply_theme".into(), "ppt__apply_theme".into()),
            ("search_replace".into(), "ppt__search_replace".into()),
            ("compose_svg".into(), "ppt__compose_svg".into()),
        ]),
    );
    libs.insert(
        "pdf".into(),
        BTreeMap::from([
            ("inspect".into(), "pdf__inspect".into()),
            ("read_pages".into(), "pdf__read_pages".into()),
            ("search".into(), "pdf__search".into()),
            ("merge".into(), "pdf__merge".into()),
            ("split".into(), "pdf__split".into()),
            ("modify_pages".into(), "pdf__modify_pages".into()),
            ("add_annotations".into(), "pdf__add_annotations".into()),
            ("render_pages".into(), "pdf__render_pages".into()),
            ("watermark".into(), "pdf__watermark".into()),
            ("add_page_numbers".into(), "pdf__add_page_numbers".into()),
            ("edit_metadata".into(), "pdf__edit_metadata".into()),
        ]),
    );
    libs
}

pub fn execute_js(workspace_root: &Path, code: &str) -> Result<JsRunOutcome> {
    let libs = office_libraries();
    let mut runtime = Runtime::new_repl(libs.clone())?;
    runtime.install_static_libraries(&libs)?;
    let log_start = runtime.logs_len();
    runtime.prepare_segment(code, libs, false)?;

    let mut tool_calls = 0usize;

    loop {
        match runtime.next() {
            State::Action(action) => match action.kind {
                ActionKind::Tool { name, args } => {
                    tool_calls += 1;
                    let (val, is_err) = match call_office_tool(workspace_root, &name, args) {
                        Ok(v) => (v, false),
                        Err(err) => (json!({ "error": format!("{err:#}") }), true),
                    };
                    runtime.resume_action(&action.id, val, is_err)?;
                }
                ActionKind::ParallelReads { operations } => {
                    let mut out = Vec::with_capacity(operations.len());
                    for (name, args) in operations {
                        tool_calls += 1;
                        let (val, is_err) = match call_office_tool(workspace_root, &name, args) {
                            Ok(v) => (v, false),
                            Err(err) => (json!({ "error": format!("{err:#}") }), true),
                        };
                        out.push(json!({ "failed": is_err, "value": val }));
                    }
                    runtime.resume_action(&action.id, Value::Array(out), false)?;
                }
                other => {
                    runtime.resume_action(
                        &action.id,
                        json!({ "error": format!("unsupported VM action in quickoffice sandbox: {other:?}") }),
                        true,
                    )?;
                }
            },
            State::Returned(val) => {
                let mut final_val = val;
                if final_val.is_null() {
                    let sinks = runtime.segment_expr_sinks();
                    if let Some(last) = sinks.into_iter().last() {
                        final_val = last;
                    }
                }
                let logs = runtime.logs_since(log_start);
                return Ok(JsRunOutcome {
                    value: final_val,
                    logs,
                    tool_calls,
                });
            }
            State::Failed(err) => {
                let msg = err
                    .get("message")
                    .or_else(|| err.get("error"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| err.to_string());
                bail!("JS execution failed: {msg}");
            }
            State::Waiting => bail!("JS execution suspended unexpectedly"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_vm_creates_excel_word_and_svg_compiled_pptx_in_one_turn() {
        let dir = tempfile::tempdir().unwrap();
        let code = r##"
            // 1. Create a real Excel workbook with live formulas
            excel.create_xlsx({
                path: "sales.xlsx",
                overwrite: true,
                workbook: {
                    sheets: [{
                        name: "Q4",
                        cells: {
                            "A1": { raw: "Region" },
                            "B1": { raw: "Revenue" },
                            "A2": { raw: "North" },
                            "B2": { raw: "1200" },
                            "A3": { raw: "South" },
                            "B3": { raw: "1850" },
                            "A4": { raw: "Total" },
                            "B4": { raw: "=SUM(B2:B3)" }
                        }
                    }]
                }
            });
            const sheet = excel.read_range({ path: "sales.xlsx", sheet: "Q4", range: "A1:B4" });

            // 2. Generate a native Word document summarizing the workbook
            word.create_docx({
                path: "report.docx",
                title: "Q4 Revenue Report",
                blocks: [
                    { id: "h1", type: "heading", level: 1, runs: [{ text: "Q4 Revenue Report" }] },
                    { id: "p1", type: "paragraph", runs: [{ text: "Generated by QuickOffice pure-Rust JS-VM with zero LibreOffice." }] }
                ]
            });
            const doc = word.get_outline({ path: "report.docx" });

            // 3. Compile an SVG directly into a native editable PowerPoint slide
            ppt.compose_svg({
                path: "deck.pptx",
                mode: "create",
                slides: [{
                    svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect x="0" y="0" width="1280" height="720" fill="#0f172a"/><text x="80" y="160" font-size="52" font-weight="bold" fill="#f8fafc">Q4 Revenue: $3,050</text><rect x="80" y="230" width="420" height="120" rx="16" fill="#10b981"/><text x="110" y="302" font-size="32" fill="#ffffff">North: $1,200</text></svg>'
                }]
            });
            const deck = ppt.inspect({ path: "deck.pptx" });

            ({
                excel_rows: sheet.rows ? sheet.rows.length : 0,
                word_blocks: doc.block_count || (doc.outline ? doc.outline.length : 0),
                ppt_slides: deck.slide_count || (deck.slides ? deck.slides.length : 0)
            });
        "##;
        let out = execute_js(dir.path(), code).unwrap();
        assert!(dir.path().join("sales.xlsx").is_file());
        assert!(dir.path().join("report.docx").is_file());
        assert!(dir.path().join("deck.pptx").is_file());
        assert_eq!(out.tool_calls, 6);
        assert!(out.value["ppt_slides"].as_u64().unwrap_or(0) >= 1);
    }
}
