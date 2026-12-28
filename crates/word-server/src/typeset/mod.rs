pub mod latex;
pub mod runner;
pub mod typst;

use crate::ast::{Block, BlockStyle, Document, Media, Run};
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const MAX_PDF_OUTPUT: usize = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Typst,
    Latex,
}

impl Engine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Typst => "typst",
            Self::Latex => "latex",
        }
    }
    pub fn source_ext(self) -> &'static str {
        match self {
            Self::Typst => "typ",
            Self::Latex => "tex",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EngineSelection {
    #[default]
    Typst,
    Latex,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    #[default]
    Compat,
    Pro,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TypesetStyle {
    pub body_font_size_pt: f64,
    pub western_font: String,
    pub cjk_font: String,
    pub three_line_tables: Option<bool>,
    pub bold_callouts: bool,
}

impl Default for TypesetStyle {
    fn default() -> Self {
        Self {
            body_font_size_pt: 10.5,
            western_font: "Calibri".into(),
            cjk_font: "SimSun".into(),
            three_line_tables: None,
            bold_callouts: false,
        }
    }
}

impl TypesetStyle {
    pub fn normalized(&self) -> Self {
        Self {
            body_font_size_pt: if self.body_font_size_pt.is_finite() {
                self.body_font_size_pt.clamp(5.0, 72.0)
            } else {
                10.5
            },
            western_font: if self.western_font.trim().is_empty() {
                "Calibri".into()
            } else {
                self.western_font.clone()
            },
            cjk_font: if self.cjk_font.trim().is_empty() {
                "SimSun".into()
            } else {
                self.cjk_font.clone()
            },
            three_line_tables: self.three_line_tables,
            bold_callouts: self.bold_callouts,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub profile: Profile,
    pub style: TypesetStyle,
    pub include_toc: bool,
    pub extra_blocks: Vec<ExtraBlock>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            profile: Profile::Compat,
            style: TypesetStyle::default(),
            include_toc: false,
            extra_blocks: Vec::new(),
        }
    }
}

impl RenderOptions {
    pub fn three_line_tables(&self) -> bool {
        self.style
            .three_line_tables
            .unwrap_or(matches!(self.profile, Profile::Pro))
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ExtraBlock {
    CodeBlock {
        code: String,
        #[serde(default)]
        language: Option<String>,
        #[serde(default)]
        caption: Option<String>,
    },
    MathBlock {
        #[serde(default)]
        latex: String,
        #[serde(default)]
        typst: Option<String>,
        #[serde(default)]
        display: Option<bool>,
    },
    Caption {
        text: String,
    },
    Toc,
    Raw {
        #[serde(default)]
        typst: Option<String>,
        #[serde(default)]
        tex: Option<String>,
    },
}

pub struct TypesetPdfResult {
    pub pdf_bytes: Vec<u8>,
    pub page_count: Option<u64>,
    pub compile_ms: u128,
    pub source_text: String,
    pub warnings: Vec<String>,
}

pub fn render_source(
    doc: &Document,
    extra: &[ExtraBlock],
    opts: &RenderOptions,
    engine: Engine,
    media_files: &BTreeMap<String, String>,
) -> String {
    match engine {
        Engine::Typst => typst::render_typst(doc, extra, opts, media_files),
        Engine::Latex => latex::render_latex(doc, extra, opts, media_files),
    }
}

pub fn media_rel_paths(doc: &Document) -> BTreeMap<String, String> {
    doc.media
        .keys()
        .enumerate()
        .map(|(i, key)| {
            let ext = doc
                .media
                .get(key)
                .map(|m| media_ext(&m.mime))
                .unwrap_or("png");
            (key.clone(), format!("media/img_{}.{ext}", i + 1))
        })
        .collect()
}

pub fn media_ext(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/tiff" => "tif",
        _ => "png",
    }
}

pub fn render_to_pdf(
    doc: &Document,
    extra: &[ExtraBlock],
    opts: &RenderOptions,
    engine: Engine,
    timeout_secs: u64,
) -> Result<TypesetPdfResult> {
    doc.validate()?;
    let media_files = media_rel_paths(doc);
    let source_text = render_source(doc, extra, opts, engine, &media_files);
    let compiled = runner::compile(&source_text, engine, &media_files, &doc.media, timeout_secs)?;
    Ok(TypesetPdfResult {
        pdf_bytes: compiled.pdf_bytes,
        page_count: compiled.page_count,
        compile_ms: compiled.compile_ms,
        source_text,
        warnings: compiled.warnings,
    })
}

fn hex6(color: &str) -> Option<String> {
    let hex = color.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_uppercase())
}

pub(crate) fn color6(color: Option<&String>) -> Option<String> {
    hex6(color.map(String::as_str).unwrap_or(""))
}

pub(crate) fn plain_text(runs: &[Run]) -> String {
    runs
        .iter()
        .map(|r| r.text.replace(['\r', '\n'], " "))
        .collect::<String>()
}

pub(crate) fn block_style<'a>(
    doc: &'a Document,
    id: &str,
) -> Option<&'a BlockStyle> {
    doc.block_styles.get(id).filter(|s| !s.is_empty())
}

pub(crate) fn line_spacing_mult(st: Option<&BlockStyle>) -> f64 {
    st.and_then(|s| s.line_spacing)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0)
        .clamp(0.5, 4.0)
}

pub(crate) fn column_count(rows: &[crate::ast::Row]) -> usize {
    rows.iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| c.col_span.unwrap_or(1).max(1) as usize)
                .sum::<usize>()
        })
        .max()
        .unwrap_or(1)
        .max(1)
}

pub(crate) fn column_min_mm(rows: &[crate::ast::Row], body_size_pt: f64, padding_mm: f64) -> Vec<f64> {
    let ncols = column_count(rows);
    let cjk_w_mm = body_size_pt * 25.4 / 72.0;
    let ascii_w_mm = body_size_pt * 0.62 * 25.4 / 72.0;
    let base_min_mm = padding_mm + 2.0 * cjk_w_mm;
    let mut mins = vec![base_min_mm; ncols];
    for r in rows {
        let mut col = 0usize;
        for c in &r.cells {
            let span = (c.col_span.unwrap_or(1).max(1) as usize).min(ncols.saturating_sub(col).max(1));
            let mut longest_run = 0usize;
            let mut cur_run = 0usize;
            for ch in c.blocks.iter().filter_map(|b| b.runs()).flatten().flat_map(|run| run.text.chars()) {
                if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-') {
                    cur_run += 1;
                    if cur_run > longest_run {
                        longest_run = cur_run;
                    }
                } else {
                    cur_run = 0;
                }
            }
            let token_mm = longest_run as f64 * ascii_w_mm + padding_mm;
            let per_col_min = (token_mm / span as f64).max(base_min_mm);
            for j in col..(col + span).min(ncols) {
                mins[j] = mins[j].max(per_col_min);
            }
            col += span;
        }
    }
    mins
}

fn base_col_widths_mm(
    rows: &[crate::ast::Row],
    usable_mm: f64,
    body_size_pt: f64,
    padding_mm: f64,
) -> Vec<f64> {
    let weights = column_weights(rows);
    let mins = column_min_mm(rows, body_size_pt, padding_mm);
    let n = weights.len().max(1);
    let usable = usable_mm.max(mins.iter().sum::<f64>().min(usable_mm).max(10.0));
    let sum_min: f64 = mins.iter().sum();
    if sum_min >= usable {
        return mins.iter().map(|m| m * (usable / sum_min.max(1.0))).collect();
    }
    let mut fixed = vec![false; n];
    let mut widths = vec![0.0_f64; n];
    loop {
        let fixed_sum: f64 = (0..n).filter(|i| fixed[*i]).map(|i| widths[i]).sum();
        let free_wsum: f64 = (0..n).filter(|i| !fixed[*i]).map(|i| weights[i]).sum();
        let mut any_new = false;
        for i in 0..n {
            if fixed[i] {
                continue;
            }
            let cand = if free_wsum > 0.0 {
                (usable - fixed_sum).max(0.0) * weights[i] / free_wsum
            } else {
                mins[i]
            };
            if cand < mins[i] - 1e-6 {
                widths[i] = mins[i];
                fixed[i] = true;
                any_new = true;
            }
        }
        if !any_new {
            for i in 0..n {
                if !fixed[i] {
                    widths[i] = if free_wsum > 0.0 {
                        (usable - fixed_sum).max(0.0) * weights[i] / free_wsum
                    } else {
                        (usable - fixed_sum) / (!fixed.iter().filter(|f| !**f).count().max(1) as f64)
                    };
                }
            }
            break;
        }
    }
    widths
}

fn table_effective_font_size_pt(rows: &[crate::ast::Row], fallback_pt: f64) -> f64 {
    let mut counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for r in rows {
        for c in &r.cells {
            for b in &c.blocks {
                if let Some(runs) = b.runs() {
                    for run in runs {
                        if run.text.trim().is_empty() {
                            continue;
                        }
                        if let Some(sz) = run.font_size_pt.filter(|s| s.is_finite() && *s > 0.0) {
                            let key = (sz * 20.0).round() as u32;
                            *counts.entry(key).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(k, _)| k as f64 / 20.0)
        .unwrap_or(fallback_pt)
}

pub(crate) fn constrained_col_widths_mm(
    rows: &[crate::ast::Row],
    usable_mm: f64,
    body_size_pt: f64,
    padding_mm: f64,
) -> Vec<f64> {
    let eff_size_pt = table_effective_font_size_pt(rows, body_size_pt);
    let mut widths = base_col_widths_mm(rows, usable_mm, eff_size_pt, padding_mm);
    let ncols = widths.len();
    if ncols < 2 || rows.is_empty() {
        return widths;
    }
    let cjk_w_mm = eff_size_pt * 25.4 / 72.0;
    let mins = column_min_mm(rows, eff_size_pt, padding_mm);
    let data_rows: Vec<&crate::ast::Row> = if rows.len() >= 2 {
        rows.iter().skip(1).collect()
    } else {
        rows.iter().collect()
    };

    let mut need_mm = vec![0.0_f64; ncols];
    for j in 0..ncols {
        let mut non_empty = 0usize;
        let mut short_cnt = 0usize;
        let mut max_u = 0.0_f64;
        for r in &data_rows {
            let mut col = 0usize;
            for c in &r.cells {
                let span = (c.col_span.unwrap_or(1).max(1) as usize).max(1);
                if col == j && span == 1 {
                    let text: String = c
                        .blocks
                        .iter()
                        .filter_map(|b| b.runs())
                        .flatten()
                        .map(|run| run.text.as_str())
                        .collect();
                    let mut cjk = 0usize;
                    let mut ascii_units = 0.0_f64;
                    for ch in text.chars() {
                        if ch.is_whitespace() {
                            continue;
                        }
                        if ch.is_ascii() {
                            ascii_units += 0.55;
                        } else {
                            cjk += 1;
                        }
                    }
                    let u = cjk as f64 + ascii_units;
                    if u > 0.0 {
                        non_empty += 1;
                        if cjk > 0 && ascii_units <= cjk as f64 * 0.7 && u <= 7.5 {
                            short_cnt += 1;
                            if u > max_u {
                                max_u = u;
                            }
                        }
                    }
                }
                col += span;
            }
        }
        if non_empty >= 2 && short_cnt * 5 >= non_empty * 3 && max_u >= 2.5 {
            need_mm[j] = max_u.min(6.0) * cjk_w_mm + 5.0;
        }
    }

    let w0 = widths.clone();
    let mut deficit = vec![0.0_f64; ncols];
    let mut total_deficit = 0.0_f64;
    for j in 0..ncols {
        if need_mm[j] > 0.0 && need_mm[j] > w0[j] + 0.3 {
            deficit[j] = need_mm[j] - w0[j];
            total_deficit += deficit[j];
        }
    }
    if total_deficit <= 0.05 {
        return widths;
    }

    let mut remaining_cap = vec![0.0_f64; ncols];
    for k in 0..ncols {
        if deficit[k] > 0.0 {
            continue;
        }
        let floor = (mins[k] + 0.5).max(need_mm[k]);
        remaining_cap[k] = (w0[k] - floor).max(0.0);
    }
    let total_cap: f64 = remaining_cap.iter().sum();
    let target_transfer = total_deficit.min(total_cap);
    if target_transfer <= 1e-6 {
        return widths;
    }

    let mut given = vec![0.0_f64; ncols];
    let mut left = target_transfer;
    let mut active: Vec<usize> = (0..ncols).filter(|&k| remaining_cap[k] > 1e-6).collect();
    for _ in 0..=ncols {
        if left <= 1e-6 || active.is_empty() {
            break;
        }
        let wsum: f64 = active.iter().map(|&k| remaining_cap[k] * remaining_cap[k]).sum();
        if wsum <= 0.0 {
            break;
        }
        let mut any_capped = false;
        for &k in &active {
            let want = left * (remaining_cap[k] * remaining_cap[k]) / wsum;
            if want >= remaining_cap[k] - 1e-9 {
                let g = remaining_cap[k];
                given[k] += g;
                remaining_cap[k] = 0.0;
                any_capped = true;
            }
        }
        if any_capped {
            left = (target_transfer - given.iter().sum::<f64>()).max(0.0);
            active.retain(|&k| remaining_cap[k] > 1e-6);
            continue;
        }
        for &k in &active {
            let want = left * (remaining_cap[k] * remaining_cap[k]) / wsum;
            given[k] += want;
            remaining_cap[k] -= want;
        }
        break;
    }

    let total_given: f64 = given.iter().sum();
    if total_given <= 1e-6 {
        return widths;
    }
    for k in 0..ncols {
        widths[k] = (w0[k] - given[k]).max(mins[k].min(w0[k]));
    }
    for j in 0..ncols {
        if deficit[j] > 0.0 {
            widths[j] = w0[j] + deficit[j] * (total_given / total_deficit);
        }
    }
    widths
}

pub(crate) fn column_weights(rows: &[crate::ast::Row]) -> Vec<f64> {
    let ncols = column_count(rows);
    let mut sums = vec![0.0_f64; ncols];
    let mut counts = vec![0.0_f64; ncols];
    let mut maxima = vec![0.0_f64; ncols];
    for r in rows {
        let mut col = 0usize;
        for c in &r.cells {
            let span = (c.col_span.unwrap_or(1).max(1) as usize).min(ncols.saturating_sub(col).max(1));
            let chars: f64 = c
                .blocks
                .iter()
                .filter_map(|b| b.runs())
                .flatten()
                .map(|run| {
                    run.text
                        .chars()
                        .map(|ch| if (ch as u32) > 255 { 1.0 } else { 0.55 })
                        .sum::<f64>()
                })
                .sum();
            let per_col = (chars / span as f64).max(1.0);
            for j in col..(col + span).min(ncols) {
                sums[j] += per_col;
                counts[j] += 1.0;
                if per_col > maxima[j] {
                    maxima[j] = per_col;
                }
            }
            col += span;
        }
    }
    (0..ncols)
        .map(|j| {
            let mean = if counts[j] > 0.0 { sums[j] / counts[j] } else { 4.0 };
            let w = 0.7 * mean + 0.3 * maxima[j];
            w.clamp(3.5, 42.0)
        })
        .collect()
}

pub(crate) enum Group<'a> {
    Block(&'a Block),
    List(ListGroup<'a>),
}

pub(crate) struct ListGroup<'a> {
    pub ordered: bool,
    pub items: Vec<ListNode<'a>>,
}

pub(crate) struct ListNode<'a> {
    pub runs: &'a [Run],
    pub style: Option<&'a BlockStyle>,
    pub children: Vec<ListGroup<'a>>,
}

pub(crate) fn group_blocks(doc: &Document) -> Vec<Group<'_>> {
    let mut groups = Vec::new();
    let mut i = 0;
    while i < doc.blocks.len() {
        if matches!(doc.blocks[i], Block::ListItem { .. }) {
            let start = i;
            while i < doc.blocks.len() && matches!(doc.blocks[i], Block::ListItem { .. }) {
                i += 1;
            }
            let slice: Vec<&Block> = doc.blocks[start..i].iter().collect();
            let mut pos = 0;
            while pos < slice.len() {
                let (lvl, ord) = match slice[pos] {
                    Block::ListItem { level, ordered, .. } => (*level, *ordered),
                    _ => (0, false),
                };
                groups.push(Group::List(ListGroup {
                    ordered: ord,
                    items: parse_list_level(&slice, &mut pos, lvl, ord, doc),
                }));
            }
        } else {
            groups.push(Group::Block(&doc.blocks[i]));
            i += 1;
        }
    }
    groups
}

fn parse_list_level<'a>(
    slice: &[&'a Block],
    pos: &mut usize,
    level: u8,
    ordered: bool,
    doc: &'a Document,
) -> Vec<ListNode<'a>> {
    let mut items: Vec<ListNode<'a>> = Vec::new();
    while *pos < slice.len() {
        let Block::ListItem {
            id,
            level: l,
            ordered: o,
            runs,
        } = slice[*pos]
        else {
            break;
        };
        if *l < level {
            break;
        }
        if *l == level && *o != ordered {
            break;
        }
        if *l > level {
            if let Some(last) = items.last_mut() {
                let sub_level = *l;
                let sub_ordered = *o;
                let sub_items =
                    parse_list_level(slice, pos, sub_level, sub_ordered, doc);
                last.children.push(ListGroup {
                    ordered: sub_ordered,
                    items: sub_items,
                });
                continue;
            }
            // First item deeper than expected level: consume it as this level.
        }
        items.push(ListNode {
            runs,
            style: block_style(doc, id),
            children: Vec::new(),
        });
        *pos += 1;
    }
    items
}

pub(crate) fn extra_latex_math_to_typst(latex: &str) -> String {
    let greek = [
        ("alpha", "alpha"),
        ("beta", "beta"),
        ("gamma", "gamma"),
        ("delta", "delta"),
        ("epsilon", "epsilon"),
        ("theta", "theta"),
        ("lambda", "lambda"),
        ("mu", "mu"),
        ("pi", "pi"),
        ("sigma", "sigma"),
        ("phi", "phi"),
        ("omega", "omega"),
        ("Delta", "Delta"),
        ("Sigma", "Sigma"),
        ("Omega", "Omega"),
    ];
    let mut s = latex.to_string();
    for (name, rep) in greek {
        s = s.replace(&format!("\\{name} "), &format!("{rep} "));
        s = s.replace(&format!("\\{name}"), rep);
    }
    for (a, b) in [
        ("\\times", "times"),
        ("\\cdot", "dot.c"),
        ("\\sum", "sum"),
        ("\\int", "integral"),
        ("\\infty", "infinity"),
        ("\\leq", "<="),
        ("\\geq", ">="),
        ("\\pm", "plus.minus"),
        ("\\left", ""),
        ("\\right", ""),
        ("\\,", " "),
        ("\\sin", "sin"),
        ("\\cos", "cos"),
        ("\\log", "log"),
        ("\\max", "max"),
        ("\\min", "min"),
    ] {
        s = s.replace(a, b);
    }
    // Convert simple \frac{num}{den} patterns without nested braces.
    while let Some(pos) = s.find("\\frac{") {
        let rest = &s[pos + 6..];
        let Some(nend) = rest.find('}') else { break };
        let num = &rest[..nend];
        let after_num = &rest[nend + 1..];
        if !after_num.starts_with('{') {
            break;
        }
        let den_rest = &after_num[1..];
        let Some(dend) = den_rest.find('}') else { break };
        let den = &den_rest[..dend];
        let tail = &den_rest[dend + 1..];
        s = format!("{}({})/({}){}", &s[..pos], num, den, tail);
    }
    s
}

pub fn render_pdf_bytes(
    doc: &Document,
    extra: &[ExtraBlock],
    opts: &RenderOptions,
    engine: Engine,
    timeout_secs: u64,
) -> Result<TypesetPdfResult> {
    render_to_pdf(doc, extra, opts, engine, timeout_secs)
}

fn safe_docx_input(root: &Path, requested: &str) -> Result<PathBuf> {
    ensure!(root.is_absolute(), "workspace_root must be absolute");
    let root_c = root.canonicalize().context("invalid workspace root")?;
    let rel = Path::new(requested);
    ensure!(
        rel.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("docx")),
        "input path must end in .docx"
    );
    ensure!(
        !rel.components().any(|c| c == std::path::Component::ParentDir),
        "parent traversal is not allowed"
    );
    let candidate = if rel.is_absolute() {
        rel.to_path_buf()
    } else {
        root_c.join(rel)
    };
    let meta = fs::symlink_metadata(&candidate).context("cannot open input .docx")?;
    ensure!(!meta.is_symlink(), "input path must not be a symlink");
    let c = candidate.canonicalize()?;
    ensure!(c.starts_with(&root_c) && c.is_file(), "input path outside workspace");
    Ok(c)
}

pub fn safe_pdf_output(root: &Path, requested: &str) -> Result<PathBuf> {
    ensure!(root.is_absolute(), "workspace_root must be absolute");
    let root_c = root.canonicalize().context("invalid workspace root")?;
    let rel = Path::new(requested);
    ensure!(
        rel.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf")),
        "output path must end in .pdf"
    );
    ensure!(
        !rel.components().any(|c| c == std::path::Component::ParentDir),
        "parent traversal is not allowed"
    );
    let candidate = if rel.is_absolute() {
        rel.to_path_buf()
    } else {
        root_c.join(rel)
    };
    match fs::symlink_metadata(&candidate) {
        Ok(meta) => {
            ensure!(!meta.is_symlink(), "output PDF must not be a symlink");
            ensure!(meta.is_file(), "output PDF path exists and is not a file");
            let c = candidate.canonicalize()?;
            ensure!(c.starts_with(&root_c), "output path outside workspace");
            Ok(c)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let parent = candidate
                .parent()
                .context("missing parent directory")?
                .canonicalize()
                .context("parent directory must exist")?;
            ensure!(parent.starts_with(&root_c) && parent.is_dir(), "parent outside workspace");
            Ok(parent.join(candidate.file_name().context("missing file name")?))
        }
        Err(e) => Err(e).context("cannot inspect output PDF path"),
    }
}

fn write_atomic(path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(
        path.parent().context("missing output parent")?,
    )?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if overwrite {
        tmp.persist(path).map_err(|e| e.error)?;
    } else {
        tmp.persist_noclobber(path).map_err(|e| e.error)?;
    }
    Ok(())
}

fn to_posix_rel(root: &Path, p: &Path) -> String {
    let root_c = root
        .canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .replace("\\\\?\\", "")
        .replace('\\', "/");
    let ps = p.to_string_lossy().replace("\\\\?\\", "").replace('\\', "/");
    ps.strip_prefix(&(root_c.trim_end_matches('/').to_string() + "/"))
        .map(str::to_string)
        .unwrap_or(ps)
}

fn source_sidecar(pdf_path: &Path, engine: Engine) -> PathBuf {
    let stem = pdf_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let clean_stem = stem
        .strip_suffix(".typst")
        .or_else(|| stem.strip_suffix(".latex"))
        .unwrap_or(stem);
    pdf_path.with_file_name(format!("{clean_stem}.{}", engine.source_ext()))
}

fn default_pdf_name(input_docx_path: Option<&str>, engine: Engine) -> String {
    let stem = input_docx_path
        .and_then(|p| Path::new(p).file_stem().and_then(|s| s.to_str()))
        .filter(|s| !s.is_empty())
        .unwrap_or("document");
    format!("{stem}.{}.pdf", engine.as_str())
}

pub fn run_export_tool(root: &Path, v: &Value) -> Result<Value> {
    let args: ExportTypesetArgs = serde_json::from_value(v.clone())
        .context("invalid arguments for word__export_typeset_pdf")?;
    let (doc, used_path): (Document, Option<String>) = if let Some(d) = args.document.clone() {
        (d, None)
    } else if let Some(p) = &args.path {
        let file = safe_docx_input(root, p)?;
        let bytes = fs::read(file)?;
        ensure!(bytes.len() <= 64 * 1024 * 1024, "DOCX exceeds 64 MiB budget");
        (crate::ooxml::parse(&bytes)?, Some(p.clone()))
    } else {
        (
            Document {
                title: args.title.clone().unwrap_or_else(|| Document::default().title),
                blocks: args.blocks.clone(),
                ..Document::default()
            },
            None,
        )
    };

    let opts = RenderOptions {
        profile: args.profile,
        style: args.style.normalized(),
        include_toc: args.include_toc,
        extra_blocks: args.extra_blocks.clone(),
    };
    let timeout_secs = args.timeout_seconds.clamp(5, 600);
    let engines: Vec<Engine> = match args.engine {
        EngineSelection::Typst => vec![Engine::Typst],
        EngineSelection::Latex => vec![Engine::Latex],
        EngineSelection::Both => vec![Engine::Typst, Engine::Latex],
    };

    let mut targets: Vec<(Engine, PathBuf)> = Vec::new();
    if engines.len() == 1 {
        let eng = engines[0];
        let requested = args
            .output_path
            .clone()
            .unwrap_or_else(|| default_pdf_name(used_path.as_deref(), eng));
        targets.push((eng, safe_pdf_output(root, &requested)?));
    } else {
        let base = args
            .output_prefix
            .clone()
            .or_else(|| {
                args.output_path.as_ref().map(|p| {
                    let p = Path::new(p);
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("document");
                    let parent = p.parent().filter(|pp| !pp.as_os_str().is_empty());
                    match parent {
                        Some(pp) => format!("{}/{}", pp.to_string_lossy().replace('\\', "/"), stem),
                        None => stem.to_string(),
                    }
                })
            })
            .unwrap_or_else(|| {
                let stem = used_path
                    .as_deref()
                    .and_then(|p| Path::new(p).file_stem().and_then(|s| s.to_str()))
                    .unwrap_or("document");
                stem.to_string()
            });
        for eng in engines {
            let requested = format!("{base}.{}.pdf", eng.as_str());
            targets.push((eng, safe_pdf_output(root, &requested)?));
        }
    }

    let mut outputs = Vec::new();
    for (eng, pdf_path) in targets {
        let result = render_to_pdf(&doc, &opts.extra_blocks, &opts, eng, timeout_secs)
            .with_context(|| format!("{} compilation failed", eng.as_str()))?;
        ensure!(
            result.pdf_bytes.len() <= MAX_PDF_OUTPUT,
            "generated PDF exceeds size budget"
        );
        write_atomic(&pdf_path, &result.pdf_bytes, args.overwrite).with_context(|| {
            format!("cannot save PDF (use overwrite: true if it exists): {}", pdf_path.display())
        })?;
        let mut source_rel = None;
        if args.keep_sources {
            let sp = source_sidecar(&pdf_path, eng);
            fs::write(&sp, result.source_text.as_bytes())?;
            source_rel = Some(to_posix_rel(root, &sp));
        }
        outputs.push(json!({
            "engine": eng.as_str(),
            "pdf_path": to_posix_rel(root, &pdf_path),
            "source_path": source_rel,
            "page_count": result.page_count,
            "compile_ms": result.compile_ms,
            "size_bytes": result.pdf_bytes.len(),
            "warnings": result.warnings.iter().take(10).collect::<Vec<_>>(),
        }));
    }

    if outputs.len() == 1 {
        let mut one = outputs.pop().unwrap();
        one["ok"] = json!(true);
        Ok(one)
    } else {
        Ok(json!({"ok": true, "outputs": outputs}))
    }
}

fn default_true() -> bool {
    true
}
fn default_timeout_seconds() -> u64 {
    120
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExportTypesetArgs {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub document: Option<Document>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub engine: EngineSelection,
    #[serde(default)]
    pub output_path: Option<String>,
    #[serde(default)]
    pub output_prefix: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
    #[serde(default)]
    pub profile: Profile,
    #[serde(default)]
    pub include_toc: bool,
    #[serde(default)]
    pub style: TypesetStyle,
    #[serde(default)]
    pub extra_blocks: Vec<ExtraBlock>,
    #[serde(default = "default_true")]
    pub keep_sources: bool,
    #[serde(default = "default_timeout_seconds")]
    pub timeout_seconds: u64,
}

pub fn decode_media_bytes(m: &Media) -> Result<Vec<u8>> {
    B64.decode(&m.data_base64).context("invalid media base64")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Align, Page};

    fn sample_doc() -> Document {
        Document {
            version: 1,
            title: "测试文档".into(),
            page: Page::default(),
            blocks: vec![
                Block::Heading {
                    id: "h1".into(),
                    level: 1,
                    align: Align::Left,
                    runs: vec![Run { text: "一、概述".into(), ..Run::default() }],
                },
                Block::Paragraph {
                    id: "p1".into(),
                    align: Align::Justify,
                    runs: vec![
                        Run { text: "中文与 English 混排 *粗体标记* #标签 ".into(), bold: Some(true), ..Run::default() },
                        Run { text: "红色下划线".into(), color: Some("#DC2626".into()), underline: Some(true), ..Run::default() },
                    ],
                },
            ],
            media: BTreeMap::new(),
            block_styles: BTreeMap::new(),
            comments: Vec::new(),
            preserved_package_base64: None,
        }
    }

    #[test]
    fn escape_special_characters_do_not_break_syntax() {
        let doc = sample_doc();
        let files = media_rel_paths(&doc);
        let opts = RenderOptions::default();
        let t = typst::render_typst(&doc, &[], &opts, &files);
        let l = latex::render_latex(&doc, &[], &opts, &files);
        assert!(t.contains(r"\*粗体标记\*") && t.contains(r"\#标签"), "{t}");
        assert!(l.contains(r"\*") == false && l.contains("一、概述"), "{l}");
    }

    #[test]
    fn column_count_uses_col_span_sum() {
        let rows = vec![
            crate::ast::Row {
                id: "r1".into(),
                cells: vec![
                    crate::ast::Cell { id: "c1".into(), blocks: vec![], shading: None, col_span: Some(2), valign: Default::default() },
                    crate::ast::Cell { id: "c2".into(), blocks: vec![], shading: None, col_span: Some(2), valign: Default::default() },
                ],
            },
            crate::ast::Row {
                id: "r2".into(),
                cells: vec![
                    crate::ast::Cell { id: "c3".into(), blocks: vec![], shading: None, col_span: None, valign: Default::default() },
                    crate::ast::Cell { id: "c4".into(), blocks: vec![], shading: None, col_span: None, valign: Default::default() },
                    crate::ast::Cell { id: "c5".into(), blocks: vec![], shading: None, col_span: None, valign: Default::default() },
                ],
            },
        ];
        assert_eq!(column_count(&rows), 4);
    }

    #[test]
    fn list_grouping_nests_by_level_and_kind() {
        let mut doc = sample_doc();
        doc.blocks = vec![
            Block::ListItem { id: "l0".into(), ordered: true, level: 0, runs: vec![Run { text: "a".into(), ..Run::default() }] },
            Block::ListItem { id: "l1".into(), ordered: true, level: 1, runs: vec![Run { text: "b".into(), ..Run::default() }] },
            Block::ListItem { id: "l2".into(), ordered: false, level: 1, runs: vec![Run { text: "c".into(), ..Run::default() }] },
            Block::ListItem { id: "l3".into(), ordered: true, level: 0, runs: vec![Run { text: "d".into(), ..Run::default() }] },
        ];
        let groups = group_blocks(&doc);
        assert_eq!(groups.len(), 1);
        let Group::List(g) = &groups[0] else { panic!("expected list group") };
        assert_eq!(g.items.len(), 2);
        assert_eq!(g.items[0].children.len(), 2);
        assert_eq!(g.items[0].children[0].items.len(), 1);
        assert_eq!(g.items[0].children[1].items.len(), 1);
        assert!(g.items[0].children[1].ordered == false);
    }

    #[test]
    fn math_conversion_handles_fraction_and_greek() {
        let s = extra_latex_math_to_typst("E = \\frac{\\alpha}{2} + \\beta");
        assert_eq!(s, "E = (alpha)/(2) + beta");
    }

    #[test]
    fn output_path_rejects_parent_traversal_and_non_pdf() {
        let root = std::env::current_dir().unwrap();
        assert!(safe_pdf_output(&root, "../evil.pdf").is_err());
        assert!(safe_pdf_output(&root, "evil.docx").is_err());
        let ok = safe_pdf_output(&root, "safe-output-test.pdf");
        assert!(ok.is_ok(), "{ok:?}");
    }

    #[test]
    fn normalized_style_rejects_nan_and_clamps_size() {
        let st = TypesetStyle {
            body_font_size_pt: f64::NAN,
            ..TypesetStyle::default()
        };
        assert_eq!(st.normalized().body_font_size_pt, 10.5);
    }

    fn table_block(id: &str, nrows: usize, keep: Option<bool>) -> Block {
        let rows = (0..nrows)
            .map(|r| crate::ast::Row {
                id: format!("{id}_r{r}"),
                cells: vec![crate::ast::Cell {
                    id: format!("{id}_c{r}"),
                    blocks: vec![Block::Paragraph {
                        id: format!("{id}_p{r}"),
                        align: Align::Left,
                        runs: vec![Run { text: format!("第{r}行"), ..Run::default() }],
                    }],
                    shading: None,
                    col_span: None, valign: Default::default(),
                }],
            })
            .collect();
        Block::Table { id: id.into(), rows, keep_together: keep }
    }

    #[test]
    fn table_keep_together_explicit_overrides_row_count_default() {
        let mut doc = sample_doc();
        let opts = RenderOptions::default();
        let files = media_rel_paths(&doc);

        doc.blocks = vec![table_block("t_small_auto", 3, None)];
        let t = typst::render_typst(&doc, &[], &opts, &files);
        assert!(t.contains("breakable: false"), "{t}");

        doc.blocks = vec![table_block("t_small_break", 3, Some(false))];
        let t = typst::render_typst(&doc, &[], &opts, &files);
        assert!(t.contains("breakable: true") && !t.contains("breakable: false"), "{t}");

        doc.blocks = vec![table_block("t_large_keep", 30, Some(true))];
        let t = typst::render_typst(&doc, &[], &opts, &files);
        assert!(t.contains("breakable: false") && !t.contains("breakable: true"), "{t}");

        doc.blocks = vec![table_block("t_large_auto", 30, None)];
        let t = typst::render_typst(&doc, &[], &opts, &files);
        assert!(t.contains("breakable: true") && !t.contains("breakable: false"), "{t}");
    }

    #[test]
    fn table_caption_binding_respects_keep_together_and_json_field() {
        let mut doc = sample_doc();
        let cap = Block::Paragraph {
            id: "cap".into(),
            align: Align::Center,
            runs: vec![Run { text: "表 9 跨页控制测试".into(), ..Run::default() }],
        };
        let files = media_rel_paths(&doc);

        let tbl_json: Block = serde_json::from_value(serde_json::json!({
            "type": "table",
            "id": "t_json",
            "keepTogether": false,
            "rows": [{
                "id": "jr1",
                "cells": [{"id": "jc1", "blocks": [{"id": "jp1", "type": "paragraph", "align": "left", "runs": [{"text": "头"}]}]}]
            }]
        })).unwrap();
        assert!(matches!(tbl_json, Block::Table { keep_together: Some(false), .. }));

        doc.blocks = vec![cap.clone(), tbl_json];
        let t = typst::render_typst(&doc, &[], &RenderOptions::default(), &files);
        assert!(t.contains("sticky: true") && t.contains("breakable: true") && t.contains("table.header("), "{t}");

        doc.blocks = vec![cap, table_block("t_long_keep", 25, Some(true))];
        let t = typst::render_typst(&doc, &[], &RenderOptions::default(), &files);
        assert!(t.contains("breakable: false") && !t.contains("sticky: true"), "{t}");
        assert_eq!(t.matches("#table(").count(), 1, "{t}");

        let mut three_line_opts = RenderOptions::default();
        three_line_opts.profile = Profile::Pro;
        doc.blocks = vec![table_block("t_3line_break", 3, Some(false))];
        let t = typst::render_typst(&doc, &[], &three_line_opts, &files);
        assert!(t.contains("table.header(") && t.contains("breakable: true"), "{t}");
        assert!(t.contains("align: left + horizon"), "{t}");

        doc.blocks = vec![table_block("t_grid_horizon", 2, None)];
        let tg = typst::render_typst(&doc, &[], &RenderOptions::default(), &files);
        assert!(tg.contains("align: left + horizon"), "{tg}");
    }

    #[test]
    fn cell_valign_param_maps_to_typst_and_defaults_center() {
        let c_def: crate::ast::Cell = serde_json::from_value(serde_json::json!({
            "id": "c0", "blocks": []
        })).unwrap();
        assert_eq!(c_def.valign, crate::ast::VAlign::Center);

        let mut doc = sample_doc();
        let mut blk = table_block("tv", 1, None);
        if let Block::Table { rows, .. } = &mut blk {
            for (i, v) in [crate::ast::VAlign::Top, crate::ast::VAlign::Center, crate::ast::VAlign::Bottom].into_iter().enumerate() {
                let mut c = rows[0].cells[0].clone();
                c.id = format!("vc{i}");
                for b in &mut c.blocks {
                    if let Block::Paragraph { id, .. } = b {
                        *id = format!("vp{i}");
                    }
                }
                c.valign = v;
                rows[0].cells.push(c);
            }
        }
        doc.blocks = vec![blk];
        let t = typst::render_typst(&doc, &[], &RenderOptions::default(), &files_for(&doc));
        assert!(t.contains("align: left + horizon"), "{t}");
        assert!(t.contains("align: top") && t.contains("align: bottom"), "{t}");
        assert!(!t.contains("align: horizon"), "center cells use table default without redundant cell align: {t}");
    }

    fn files_for(doc: &Document) -> BTreeMap<String, String> {
        media_rel_paths(doc)
    }

    #[test]
    fn toc_block_placement_and_include_toc_dedup() {
        let mut doc = sample_doc();
        doc.blocks = vec![
            Block::Heading { id: "ht".into(), level: 1, align: Align::Center, runs: vec![Run { text: "年度报告".into(), ..Run::default() }] },
            Block::Paragraph { id: "pt".into(), align: Align::Center, runs: vec![Run { text: "编制部门".into(), ..Run::default() }] },
            Block::Toc { id: "toc1".into(), title: None, depth: Some(2), page_break_after: Some(true) },
            Block::Heading { id: "h1".into(), level: 1, align: Align::Left, runs: vec![Run { text: "第一章 总览".into(), ..Run::default() }] },
        ];
        let files = media_rel_paths(&doc);
        let mut opts = RenderOptions::default();
        let t = typst::render_typst(&doc, &[], &opts, &files);
        let p_title = t.find("年度报告").unwrap();
        let p_outl = t.find("#outline(").unwrap();
        let p_ch = t.find("第一章 总览").unwrap();
        assert!(p_title < p_outl && p_outl < p_ch, "{t}");
        assert!(t.contains("#outline(title: [目录], depth: 2)\n#pagebreak()"), "{t}");

        opts.include_toc = true;
        let t_inc = typst::render_typst(&doc, &[], &opts, &files);
        assert_eq!(t_inc.matches("#outline(").count(), 1, "no duplicate TOC: {t_inc}");

        if let Block::Toc { page_break_after, .. } = &mut doc.blocks[2] {
            *page_break_after = Some(false);
        }
        opts.include_toc = false;
        let t_nopb = typst::render_typst(&doc, &[], &opts, &files);
        assert!(t_nopb.contains("#outline(") && !t_nopb.contains("#pagebreak()"), "{t_nopb}");

        doc.blocks.remove(2);
        let t_legacy = typst::render_typst(&doc, &[], &opts, &files);
        assert!(!t_legacy.contains("#outline("), "{t_legacy}");
        opts.include_toc = true;
        let t_legacy_inc = typst::render_typst(&doc, &[], &opts, &files);
        assert!(t_legacy_inc.starts_with("#set") || t_legacy_inc.contains("#outline(title: [目录], depth: 4)"), "{t_legacy_inc}");
        let p_top_outl = t_legacy_inc.find("#outline(").unwrap();
        assert!(p_top_outl < t_legacy_inc.find("年度报告").unwrap(), "{t_legacy_inc}");

        let l = latex::render_latex(&doc, &[], &opts, &files);
        assert!(l.contains("\\tableofcontents"), "{l}");
    }

    #[test]
    fn heading_uniform_size_hoisted_and_short_label_min_width() {
        let mut doc = sample_doc();
        doc.blocks = vec![
            Block::Heading {
                id: "h_big".into(), level: 1, align: Align::Center,
                runs: vec![Run { text: "大号标题".into(), font_size_pt: Some(22.0), ..Run::default() }],
            },
            Block::Heading {
                id: "h_def".into(), level: 2, align: Align::Left,
                runs: vec![Run { text: "默认标题".into(), ..Run::default() }],
            },
        ];
        let files = media_rel_paths(&doc);
        let t = typst::render_typst(&doc, &[], &RenderOptions::default(), &files);
        assert!(t.contains("#{\nshow heading.where(level: 1): set text(size: 22.00pt)"), "{t}");
        let hseg = t.split("heading(level: 1").nth(1).unwrap();
        let hline = hseg.split('\n').next().unwrap_or("");
        assert!(!hline.contains("size:"), "heading body runs must not carry inline size: {t}");
        assert!(!t.lines().any(|l| l.trim() == "[" || l.trim() == "]"), "no stray literal brackets: {t}");

        let mk_row = |rid: &str, vals: &[&str]| crate::ast::Row {
            id: rid.into(),
            cells: vals.iter().enumerate().map(|(i, v)| crate::ast::Cell {
                id: format!("{rid}c{i}"),
                blocks: vec![Block::Paragraph { id: format!("{rid}p{i}"), align: Align::Left, runs: vec![Run { text: v.to_string(), ..Run::default() }] }],
                shading: None, col_span: None, valign: Default::default(),
            }).collect(),
        };
        let rows = vec![
            mk_row("r0", &["责任岗位", "主要职责说明"]),
            mk_row("r1", &["电气工程师", "统筹日常巡检与电气安全管理工作，负责配电箱与设备接地检查"]),
            mk_row("r2", &["IT 运维", "负责日常安全巡查记录与隐患整改跟踪闭环处理工作"]),
            mk_row("r3", &["信息安全员", "组织应急演练与账号权限审批，定期归档审计记录并上报"]),
        ];
        let widths = constrained_col_widths_mm(&rows, 155.0, 10.5, 7.5);
        let cjk_w = 10.5 * 25.4 / 72.0;
        assert!(widths[0] >= 5.0 * cjk_w + 3.5, "short label col width should fit 5-char label on one line: {widths:?}");
        assert!((widths.iter().sum::<f64>() - 155.0).abs() < 0.05, "total width must be conserved: {widths:?}");

        let mut wide_rows = vec![mk_row("w0", &["项目编码", "项目名称", "预算方向", "2026 实际", "2027 预算", "同比变化", "负责团队", "交付节点"])];
        for i in 0..19 {
            wide_rows.push(mk_row(&format!("w{}", i + 1), &[
                "RD-2027-VIS-001",
                if i % 2 == 0 { "8K 线扫光学标定平台" } else { "高反光表面偏振补光模组研发" },
                "光学硬件",
                "120.0",
                "165.5",
                "37.9%",
                "视觉一组",
                "2027-06",
            ]));
        }
        let base_w = base_col_widths_mm(&wide_rows, 172.0, 7.0, 7.5);
        let got_w = constrained_col_widths_mm(&wide_rows, 172.0, 7.0, 7.5);
        assert!(got_w[1] >= base_w[1] - 0.05, "wide project-name col must not be squeezed: base={base_w:?} got={got_w:?}");
        assert!((got_w.iter().sum::<f64>() - 172.0).abs() < 0.05, "wide table total width must be conserved: {got_w:?}");

        let mut explicit_sz_rows = wide_rows.clone();
        for r in explicit_sz_rows.iter_mut().skip(1) {
            for c in r.cells.iter_mut() {
                for b in c.blocks.iter_mut() {
                    if let Block::Paragraph { runs, .. } = b {
                        for run in runs.iter_mut() {
                            run.font_size_pt = Some(7.0);
                        }
                    }
                }
            }
        }
        let got_explicit = constrained_col_widths_mm(&explicit_sz_rows, 172.0, 10.5, 7.5);
        assert!(got_explicit[1] >= 38.0, "table col widths must use table run font size (7pt) instead of body size (10.5pt): {got_explicit:?}");
        assert!((got_explicit.iter().sum::<f64>() - 172.0).abs() < 0.05, "{got_explicit:?}");
    }
}
