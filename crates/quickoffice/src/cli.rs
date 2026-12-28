//! Zero-dependency CLI subcommands for `quickoffice`.

use crate::dispatch::call_office_tool;
use crate::js_vm::execute_js;
use crate::mcp;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::PathBuf;

const HELP: &str = r#"QuickOffice — Pure-Rust, Zero-Office/LibreOffice AI Word, Excel, PowerPoint & PDF Engine

USAGE:
  quickoffice mcp [--workspace <dir>]
      Start the MCP JSON-RPC stdio server for Claude Code / Cursor / Codex / Trae / Antigravity.

  quickoffice run <script.js> [--workspace <dir>]
      Execute a cross-document JavaScript workflow (`word.*`, `excel.*`, `ppt.*`, `pdf.*`) in the embedded JS-VM.

  quickoffice call <tool_name> '<json_args>' [--workspace <dir>]
      Invoke any individual office tool directly (e.g. `word__create_docx`, `excel__read_range`, `ppt__compose_svg`, `pdf__inspect`).

  quickoffice inspect <file.docx|xlsx|pptx|pdf> [--workspace <dir>]
      Inspect structure, outline, sheets, slides, or PDF metadata as JSON.

  quickoffice skill
      Print the built-in AI Office Playbook (SKILL.md).

  quickoffice --version | --help
"#;

fn next_arg(args: &[String], idx: &mut usize, flag: &str) -> Result<String> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .with_context(|| format!("missing value after `{flag}`"))
}

pub fn run_cli(args: Vec<String>) -> Result<()> {
    let Some(cmd) = args.first().map(String::as_str) else {
        print!("{HELP}");
        return Ok(());
    };
    let rest = &args[1..];
    match cmd {
        "-h" | "--help" | "help" => {
            print!("{HELP}");
            Ok(())
        }
        "-V" | "--version" | "version" => {
            println!("quickoffice {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "skill" => {
            print!("{}", include_str!("../../../skills/quickoffice/SKILL.md"));
            Ok(())
        }
        "mcp" => {
            let mut workspace = std::env::current_dir()?;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--workspace" | "-w" => {
                        workspace = PathBuf::from(next_arg(rest, &mut i, "--workspace")?)
                    }
                    other => bail!("unknown option for `mcp`: {other}"),
                }
                i += 1;
            }
            mcp::serve_stdio(workspace)
        }
        "run" => {
            let mut script: Option<PathBuf> = None;
            let mut workspace = std::env::current_dir()?;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--workspace" | "-w" => {
                        workspace = PathBuf::from(next_arg(rest, &mut i, "--workspace")?)
                    }
                    arg if !arg.starts_with('-') && script.is_none() => {
                        script = Some(PathBuf::from(arg))
                    }
                    other => bail!("unknown option for `run`: {other}"),
                }
                i += 1;
            }
            let script = script.context("usage: quickoffice run <script.js> [--workspace <dir>]")?;
            let code = std::fs::read_to_string(&script)
                .with_context(|| format!("failed to read {}", script.display()))?;
            let out = execute_js(&workspace, &code)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "result": out.value,
                    "tool_calls": out.tool_calls,
                    "logs": out.logs,
                }))?
            );
            Ok(())
        }
        "call" => {
            let mut pos = Vec::new();
            let mut workspace = std::env::current_dir()?;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--workspace" | "-w" => {
                        workspace = PathBuf::from(next_arg(rest, &mut i, "--workspace")?)
                    }
                    other => pos.push(other.to_owned()),
                }
                i += 1;
            }
            if pos.len() != 2 {
                bail!("usage: quickoffice call <tool_name> '<json_args>' [--workspace <dir>]");
            }
            let parsed: Value = serde_json::from_str(&pos[1])
                .context("second argument must be a valid JSON object")?;
            let out = call_office_tool(&workspace, &pos[0], parsed)?;
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        }
        "inspect" => {
            let mut file: Option<String> = None;
            let mut workspace = std::env::current_dir()?;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--workspace" | "-w" => {
                        workspace = PathBuf::from(next_arg(rest, &mut i, "--workspace")?)
                    }
                    arg if !arg.starts_with('-') && file.is_none() => file = Some(arg.to_owned()),
                    other => bail!("unknown option for `inspect`: {other}"),
                }
                i += 1;
            }
            let path = file.context("usage: quickoffice inspect <file.docx|xlsx|pptx|pdf>")?;
            let lower = path.to_ascii_lowercase();
            let tool = if lower.ends_with(".docx") {
                "word__get_outline"
            } else if lower.ends_with(".xlsx") {
                "excel__inspect"
            } else if lower.ends_with(".pptx") {
                "ppt__inspect"
            } else if lower.ends_with(".pdf") {
                "pdf__inspect"
            } else {
                bail!("unsupported extension for `{path}`; expected .docx, .xlsx, .pptx, or .pdf")
            };
            let out = call_office_tool(&workspace, tool, json!({ "path": path }))?;
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        }
        other => bail!("unknown command `{other}` (run `quickoffice --help`)"),
    }
}
