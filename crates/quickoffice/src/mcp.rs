//! JSON-RPC 2.0 MCP server over stdio (`quickoffice mcp`).
//!
//! Exposes `quickoffice_run_js` (cross-document Rust JS-VM) plus all pure-Rust Word,
//! Excel, PowerPoint (including SVG-to-PPTX), and PDF tools for Claude Code, Cursor,
//! OpenAI Codex, Trae, Antigravity, Windsurf, and Cline.

use crate::dispatch::call_office_tool;
use crate::js_vm::execute_js;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const SERVER_NAME: &str = "quickoffice";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
const SKILL_MD: &str = include_str!("../../../skills/quickoffice/SKILL.md");
const SCHEMAS_JSON: &str = include_str!("schemas.json");

fn tool_definitions() -> Value {
    let mut tools = vec![json!({
        "name": "quickoffice_run_js",
        "description": "Execute ES2023 JavaScript inside QuickOffice's embedded Rust JS-VM with live `word.*`, `excel.*`, `ppt.*`, and `pdf.*` libraries. Preferred for cross-document workflows (e.g., read Excel -> compute aggregates -> generate Word report + SVG-compiled editable PPTX + inspect/merge/watermark PDF) in ONE turn.",
        "inputSchema": {
            "type": "object",
            "required": ["code"],
            "properties": {
                "code": {
                    "type": "string",
                    "description": "JavaScript statements using `word.*`, `excel.*`, `ppt.*`, `pdf.*`. End with a bare expression to return JSON."
                }
            },
            "additionalProperties": false
        }
    })];
    if let Ok(Value::Array(extracted)) = serde_json::from_str::<Value>(SCHEMAS_JSON) {
        tools.extend(extracted);
    }
    Value::Array(tools)
}

fn call_tool(workspace_root: &Path, name: &str, args: Value) -> Value {
    let res = if name == "quickoffice_run_js" {
        let code = args["code"].as_str().unwrap_or("");
        execute_js(workspace_root, code).map(|out| {
            json!({
                "ok": true,
                "result": out.value,
                "tool_calls": out.tool_calls,
                "logs": out.logs,
            })
        })
    } else {
        call_office_tool(workspace_root, name, args)
    };

    match res {
        Ok(val) => json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
            }],
            "isError": false
        }),
        Err(err) => json!({
            "content": [{
                "type": "text",
                "text": format!("Error: {err:#}")
            }],
            "isError": true
        }),
    }
}

pub fn handle_rpc(workspace_root: &Path, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => {
            let proto = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2024-11-05");
            Ok(json!({
                "protocolVersion": proto,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": SERVER_NAME,
                    "version": SERVER_VERSION
                },
                "instructions": "QuickOffice is a pure-Rust, zero-LibreOffice Word/Excel/PPT/PDF engine. Use `quickoffice_run_js` for multi-step or cross-document workflows (`word.*`, `excel.*`, `ppt.*`, `pdf.*`), or invoke any individual `word__*`, `excel__*`, `ppt__*`, `pdf__*` tool directly."
            }))
        }
        "notifications/initialized" | "notifications/cancelled" => return None,
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            Ok(call_tool(workspace_root, name, args))
        }
        "resources/list" => Ok(json!({
            "resources": [{
                "uri": "quickoffice://skill",
                "name": "QuickOffice AI Document Playbook",
                "description": "Guide to zero-dependency Word, Excel, SVG-to-PPTX PowerPoint, PDF editing, and JS-VM cross-document automation.",
                "mimeType": "text/markdown"
            }]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            if uri == "quickoffice://skill" {
                Ok(json!({
                    "contents": [{
                        "uri": "quickoffice://skill",
                        "mimeType": "text/markdown",
                        "text": SKILL_MD
                    }]
                }))
            } else {
                Err((-32602, format!("unknown resource URI: {uri}")))
            }
        }
        other => {
            if id.is_none() {
                return None;
            }
            Err((-32601, format!("method not found: {other}")))
        }
    };

    let id = id?;
    Some(match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": res
        }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        }),
    })
}

pub fn serve_stdio(workspace_root: PathBuf) -> anyhow::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };
        if let Some(resp) = handle_rpc(&workspace_root, &req) {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_lists_all_four_office_domains_and_executes_js() {
        let dir = tempfile::tempdir().unwrap();
        let init = handle_rpc(
            dir.path(),
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}),
        )
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "quickoffice");

        let tools = handle_rpc(
            dir.path(),
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        )
        .unwrap();
        let arr = tools["result"]["tools"].as_array().unwrap();
        assert!(arr.len() >= 35, "expected 35+ office tools, got {}", arr.len());

        let call = handle_rpc(
            dir.path(),
            &json!({
                "jsonrpc":"2.0",
                "id":3,
                "method":"tools/call",
                "params":{
                    "name":"quickoffice_run_js",
                    "arguments":{
                        "code":"word.create_docx({path:'hello.docx',title:'Hi',blocks:[{id:'h1',type:'heading',level:1,runs:[{text:'Hi'}]}]}); word.get_outline({path:'hello.docx'});"
                    }
                }
            }),
        )
        .unwrap();
        assert_eq!(call["result"]["isError"], false);
        assert!(dir.path().join("hello.docx").is_file());
    }
}
