//! Unified pure-Rust dispatcher across Word (`rust-docx`), Excel (`excel-editor-engine`),
//! PowerPoint (`rust-pptx`), and PDF (`rust-pdf`).

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::path::Path;

/// Strip Windows verbatim prefix (`\\?\`) so downstream engines receive portable paths.
pub fn strip_verbatim_prefix(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        raw.to_owned()
    }
}

pub fn canonical_workspace_string(workspace_root: &Path) -> Result<String> {
    let canon = std::fs::canonicalize(workspace_root)
        .with_context(|| format!("workspace directory not found: {}", workspace_root.display()))?;
    Ok(strip_verbatim_prefix(&canon.to_string_lossy()))
}

pub fn call_office_tool(
    workspace_root: &Path,
    tool_name: &str,
    arguments: Value,
) -> Result<Value> {
    let root = canonical_workspace_string(workspace_root)?;
    if tool_name.starts_with("word__") {
        rust_docx::tool_rpc::call(tool_name, &root, arguments)
    } else if tool_name.starts_with("excel__") {
        excel_editor_engine::tool_rpc::call(tool_name, &root, arguments)
    } else if tool_name.starts_with("ppt__") {
        rust_pptx::tool_rpc::call(tool_name, &root, arguments)
    } else if tool_name.starts_with("pdf__") {
        rust_pdf::tool_rpc::call(tool_name, &root, arguments)
    } else {
        bail!(
            "unknown office tool `{tool_name}` (expected `word__*`, `excel__*`, `ppt__*`, or `pdf__*`)"
        )
    }
}
