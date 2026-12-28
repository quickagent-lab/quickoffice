use super::{Engine, decode_media_bytes};
use crate::ast::Media;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const TYPST_BRIDGE_SCRIPT: &str = r#"
import json, sys
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")
import typst

root = sys.argv[1]
try:
    compiler = typst.Compiler(input="main.typ", root=root)
    data, warns = compiler.compile_with_warnings(input="main.typ", format="pdf", root=root)
    with open("main.pdf", "wb") as f:
        f.write(data)
    print(json.dumps({"ok": True, "warnings": [getattr(w, "message", str(w)) for w in warns]}, ensure_ascii=True))
except Exception as e:
    msg = str(e)
    diag = getattr(e, "diagnostic", "") or ""
    print(json.dumps({"ok": False, "error": msg, "diagnostic": diag}, ensure_ascii=True))
    sys.exit(1)
"#;

pub struct CompiledPdf {
    pub pdf_bytes: Vec<u8>,
    pub page_count: Option<u64>,
    pub compile_ms: u128,
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
struct BridgeReply {
    ok: bool,
    #[serde(default)]
    error: String,
    #[serde(default)]
    diagnostic: String,
    #[serde(default)]
    warnings: Vec<String>,
}

fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn tail_of(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    text.chars().skip(total - max_chars).collect()
}

fn run_cmd_with_timeout(
    cmd: &mut Command,
    stdout_path: &Path,
    stderr_path: &Path,
    timeout_secs: u64,
    label: &str,
) -> Result<(bool, i32)> {
    let out_file = File::create(stdout_path)
        .with_context(|| format!("cannot create {}", stdout_path.display()))?;
    let err_file = File::create(stderr_path)
        .with_context(|| format!("cannot create {}", stderr_path.display()))?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::from(err_file));
    configure_no_window(cmd);

    let mut child = cmd
        .spawn()
        .with_context(|| format!("cannot start {label} (check PATH or *_BIN env override)"))?;
    let start = Instant::now();
    let limit = Duration::from_secs(timeout_secs.max(5));
    loop {
        match child.try_wait()? {
            Some(status) => {
                let code = status.code().unwrap_or(if status.success() { 0 } else { 1 });
                return Ok((status.success(), code));
            }
            None if start.elapsed() < limit => thread::sleep(Duration::from_millis(50)),
            None => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("{label} timed out after {timeout_secs} seconds");
            }
        }
    }
}

fn extract_error_hints(log_text: &str) -> String {
    let mut hints: Vec<&str> = Vec::new();
    for line in log_text.lines() {
        if line.starts_with('!') || line.contains("Error") || line.contains("Fatal") {
            hints.push(line);
        }
        if hints.len() >= 8 {
            break;
        }
    }
    if hints.is_empty() {
        tail_of(log_text.trim(), 1600)
    } else {
        hints.join(" | ")
    }
}

fn pdfinfo_pages(pdf_path: &Path, xelatex_bin_hint: Option<&str>) -> Option<u64> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("PDFINFO_BIN") {
        candidates.push(PathBuf::from(p));
    }
    if let Some(x) = xelatex_bin_hint {
        let xp = Path::new(x);
        if let Some(dir) = xp.parent()
            && !dir.as_os_str().is_empty()
        {
            #[cfg(windows)]
            let name = "pdfinfo.exe";
            #[cfg(not(windows))]
            let name = "pdfinfo";
            candidates.push(dir.join(name));
        }
    }
    candidates.push(PathBuf::from("pdfinfo"));

    for bin in candidates {
        let mut cmd = Command::new(&bin);
        cmd.arg(pdf_path.as_os_str())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        configure_no_window(&mut cmd);
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("Pages:") {
                    if let Ok(n) = rest.trim().parse::<u64>() {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

pub fn compile(
    source: &str,
    engine: Engine,
    media_files: &BTreeMap<String, String>,
    media: &BTreeMap<String, Media>,
    timeout_secs: u64,
) -> Result<CompiledPdf> {
    let tmp = tempfile::Builder::new()
        .prefix("qa-typeset-")
        .tempdir()
        .context("cannot create temporary directory for typesetting")?;
    let work = tmp.path().to_path_buf();
    fs::create_dir_all(work.join("media"))?;
    for (key, rel) in media_files {
        let m = media
            .get(key)
            .with_context(|| format!("media id not found in document: {key}"))?;
        let bytes = decode_media_bytes(m)?;
        ensure!(bytes.len() <= 50 * 1024 * 1024, "media item exceeds 50 MiB budget");
        let target = work.join(rel);
        fs::write(&target, bytes)
            .with_context(|| format!("cannot write media {}", target.display()))?;
    }

    match engine {
        Engine::Typst => run_typst(&work, source, timeout_secs),
        Engine::Latex => run_latex(&work, source, timeout_secs),
    }
}

fn run_typst(work: &PathBuf, source: &str, timeout_secs: u64) -> Result<CompiledPdf> {
    fs::write(work.join("main.typ"), source.as_bytes())?;
    let start = Instant::now();
    let out_log = work.join("typst_stdout.log");
    let err_log = work.join("typst_stderr.log");
    let mut warnings = Vec::new();

    if let Some(typst_bin) = std::env::var("TYPST_BIN").ok().filter(|s| !s.trim().is_empty()) {
        let root_str = work.to_string_lossy().replace('\\', "/");
        let mut cmd = Command::new(&typst_bin);
        cmd.current_dir(work)
            .args(["compile", "main.typ", "main.pdf", "--root", &root_str]);
        let (ok, code) = run_cmd_with_timeout(&mut cmd, &out_log, &err_log, timeout_secs, "typst CLI")?;
        if !ok {
            let stderr = fs::read(&err_log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            bail!("typst CLI exited with code {code}: {}", tail_of(stderr.trim(), 1800));
        }
    } else {
        let python_bin =
            std::env::var("PYTHON_BIN").unwrap_or_else(|_| "python".to_string());
        let root_str = work.to_string_lossy().replace('\\', "/");
        let mut cmd = Command::new(&python_bin);
        cmd.current_dir(work)
            .arg("-c")
            .arg(TYPST_BRIDGE_SCRIPT)
            .arg(&root_str);
        let (ok, code) = run_cmd_with_timeout(&mut cmd, &out_log, &err_log, timeout_secs, "python (typst)")?;
        let stdout_text = fs::read(&out_log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let line = stdout_text.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("");
        let parsed: Option<BridgeReply> = serde_json::from_str(line).ok();
        if !ok || parsed.as_ref().is_none_or(|p| !p.ok) {
            let stderr = fs::read(&err_log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            if let Some(p) = parsed {
                let detail = if p.diagnostic.is_empty() {
                    p.error
                } else {
                    format!("{} ({})", p.error, p.diagnostic)
                };
                bail!("typst compilation error: {detail}");
            }
            let err_tail = tail_of(stderr.trim(), 1200);
            bail!(
                "typst bridge failed (code {code}). stderr: {err_tail} (install with: pip install typst, or set PYTHON_BIN/TYPST_BIN)"
            );
        }
        if let Some(p) = parsed {
            warnings = p.warnings;
        }
    }

    let pdf_path = work.join("main.pdf");
    ensure!(pdf_path.is_file(), "typst did not produce main.pdf");
    let pdf_bytes = fs::read(&pdf_path)?;
    ensure!(pdf_bytes.starts_with(b"%PDF"), "typst output is not a valid PDF");
    let compile_ms = start.elapsed().as_millis();
    let page_count = pdfinfo_pages(&pdf_path, None);
    Ok(CompiledPdf {
        pdf_bytes,
        page_count,
        compile_ms,
        warnings,
    })
}

fn run_latex(work: &PathBuf, source: &str, timeout_secs: u64) -> Result<CompiledPdf> {
    fs::write(work.join("main.tex"), source.as_bytes())?;
    let xelatex_bin =
        std::env::var("XELATEX_BIN").unwrap_or_else(|_| "xelatex".to_string());
    let start = Instant::now();

    for pass in 1..=2 {
        let out_log = work.join(format!("xelatex_pass{pass}.stdout.log"));
        let err_log = work.join(format!("xelatex_pass{pass}.stderr.log"));
        let mut cmd = Command::new(&xelatex_bin);
        cmd.current_dir(work).args([
            "-interaction=nonstopmode",
            "-halt-on-error",
            "-no-shell-escape",
            "main.tex",
        ]);
        let (ok, code) =
            run_cmd_with_timeout(&mut cmd, &out_log, &err_log, timeout_secs, "xelatex")?;
        if !ok {
            let main_log = fs::read(work.join("main.log")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let run_log = fs::read(&out_log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let hints = if main_log.contains('!') {
                extract_error_hints(&main_log)
            } else {
                extract_error_hints(&run_log)
            };
            bail!("xelatex pass {pass} failed (exit code {code}): {hints}");
        }
    }

    let pdf_path = work.join("main.pdf");
    ensure!(pdf_path.is_file(), "xelatex did not produce main.pdf");
    let pdf_bytes = fs::read(&pdf_path)?;
    ensure!(pdf_bytes.starts_with(b"%PDF"), "xelatex output is not a valid PDF");
    let compile_ms = start.elapsed().as_millis();
    let page_count = pdfinfo_pages(&pdf_path, Some(&xelatex_bin));
    Ok(CompiledPdf {
        pdf_bytes,
        page_count,
        compile_ms,
        warnings: Vec::new(),
    })
}
