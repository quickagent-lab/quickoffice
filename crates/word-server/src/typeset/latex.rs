use super::{
    ExtraBlock, Group, ListGroup, RenderOptions, block_style, color6, constrained_col_widths_mm, group_blocks,
    line_spacing_mult, plain_text,
};
use crate::ast::{Align, Block, BlockStyle, Document, Row, Run};
use std::collections::BTreeMap;

pub fn escape_latex(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str(r"\textbackslash{}"),
            '&' => out.push_str(r"\&"),
            '%' => out.push_str(r"\%"),
            '$' => out.push_str(r"\$"),
            '#' => out.push_str(r"\#"),
            '_' => out.push_str(r"\_"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '<' => out.push_str(r"\textless{}"),
            '>' => out.push_str(r"\textgreater{}"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn escape_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for ch in url.chars() {
        match ch {
            '%' => out.push_str(r"\%"),
            '#' => out.push_str(r"\#"),
            '{' => out.push_str("%7B"),
            '}' => out.push_str("%7D"),
            '\\' => out.push('/'),
            c => out.push(c),
        }
    }
    out
}

fn safe_font_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .collect()
}

fn render_run_with_force(r: &Run, force_bold: bool) -> String {
    let mut body = escape_latex(&r.text);
    if force_bold || r.bold.unwrap_or(false) {
        body = format!(r"\textbf{{{body}}}");
    }
    if r.italic.unwrap_or(false) {
        body = format!(r"\emph{{{body}}}");
    }
    if r.underline.unwrap_or(false) {
        body = format!(r"\uline{{{body}}}");
    }
    if r.strike.unwrap_or(false) {
        body = format!(r"\sout{{{body}}}");
    }
    if let Some(va) = r.vert_align.as_deref() {
        match va {
            "superscript" | "super" => body = format!(r"\textsuperscript{{{body}}}"),
            "subscript" | "sub" => body = format!(r"\textsubscript{{{body}}}"),
            _ => {}
        }
    }
    if let Some(c) = color6(r.color.as_ref()) {
        body = format!(r"\textcolor[HTML]{{{c}}}{{{body}}}");
    }
    if let Some(sz) = r.font_size_pt.filter(|v| v.is_finite() && *v > 0.0) {
        let sz_bp = format!("{sz}bp");
        let pitch_bp = format!("{:.2}bp", sz * 1.29);
        body = format!("{{\\fontsize{{{sz_bp}}}{{{pitch_bp}}}\\selectfont {body}}}");
    }
    if let Some(ff) = r.font_family.as_deref().filter(|s| !s.trim().is_empty()) {
        body = format!("{{\\fontspec{{{}}}{{{body}}}}}", safe_font_name(ff));
    }
    if let Some(hl) = color6(r.highlight.as_ref()) {
        body = format!("{{\\setlength{{\\fboxsep}}{{1pt}}\\colorbox[HTML]{{{hl}}}{{{body}}}}}");
    }
    if let Some(link) = r.link.as_deref().filter(|s| !s.trim().is_empty()) {
        body = format!(r"\href{{{}}}{{{body}}}", escape_url(link));
    }
    body
}

fn render_runs(runs: &[Run]) -> String {
    runs.iter().map(|r| render_run_with_force(r, false)).collect()
}

fn render_runs_force(runs: &[Run], force_bold: bool) -> String {
    runs.iter()
        .map(|r| render_run_with_force(r, force_bold && r.bold.unwrap_or(true)))
        .collect()
}

fn align_decl(align: Align) -> &'static str {
    match align {
        Align::Left => r"\raggedright",
        Align::Center => r"\centering",
        Align::Right => r"\raggedleft",
        Align::Justify => r"\justifying",
    }
}

fn inline_paragraph(runs: &[Run], align: Align, style: Option<&BlockStyle>, body_size: f64, force_bold: bool) -> String {
    let mult = line_spacing_mult(style);
    let pitch_bp = format!("{:.2}bp", body_size * 1.2914 * mult);
    let mut out = String::from(r"{\setlength{\parindent}{0pt}\setlength{\parskip}{0pt}\baselineskip=");
    out.push_str(&pitch_bp);
    out.push(' ');
    out.push_str(align_decl(align));
    out.push(' ');
    if let Some(s) = style {
        if let Some(lvl) = s.indent_level.filter(|l| *l > 0) {
            let pts = (lvl.min(6) as u32) * 21;
            out.push_str(&format!("\\leftskip={pts}pt\\relax "));
        }
        if let Some(chars) = s.first_line_indent_chars.filter(|c| c.is_finite() && *c > 0.0) {
            out.push_str(&format!("\\hspace*{{{chars}em}}"));
        }
    }
    out.push_str(&render_runs_force(runs, force_bold));
    out.push_str(r"\par}");
    out
}

fn render_paragraph(
    runs: &[Run],
    align: Align,
    style: Option<&BlockStyle>,
    body_size: f64,
    bold_callouts: bool,
) -> String {
    let is_box = style.is_some_and(|s| {
        s.shading.is_some() || s.border_left.is_some() || s.border_box.is_some() || s.divider
    });
    let content = inline_paragraph(runs, align, style, body_size, bold_callouts && is_box);
    let Some(s) = style else {
        return format!("{content}\n");
    };
    let has_box = color6(s.shading.as_ref()).is_some()
        || color6(s.border_box.as_ref()).is_some()
        || color6(s.border_left.as_ref()).is_some()
        || s.divider;

    let before = s.space_before_pt.filter(|v| v.is_finite() && *v > 0.0);
    let after = s.space_after_pt.filter(|v| v.is_finite() && *v > 0.0);
    if !has_box {
        let mut out = String::new();
        if let Some(b) = before {
            out.push_str(&format!("\\vspace*{{{b}bp}}"));
            out.push('\n');
        }
        out.push_str(&content);
        if let Some(a) = after {
            out.push_str(&format!("\\vspace*{{{a}bp}}"));
        }
        out.push('\n');
        return out;
    }

    let mut opts: Vec<String> = vec![
        "enhanced".into(),
        "breakable".into(),
        "sharp corners".into(),
        "boxrule=0pt".into(),
        "colback=white".into(),
        "colframe=white".into(),
        "left=6pt".into(),
        "right=6pt".into(),
        "top=4pt".into(),
        "bottom=4pt".into(),
        format!("before skip={}bp", before.unwrap_or(4.0)),
        format!("after skip={}bp", after.unwrap_or(4.0)),
    ];
    let mut defs = String::new();
    if let Some(sh) = color6(s.shading.as_ref()) {
        defs.push_str(&format!("\\definecolor{{tsbg}}{{HTML}}{{{sh}}}\n"));
        opts.push("colback=tsbg".into());
    }
    if let Some(bb) = color6(s.border_box.as_ref()) {
        defs.push_str(&format!("\\definecolor{{tsbd}}{{HTML}}{{{bb}}}\n"));
        opts.push("boxrule=0.75pt".into());
        opts.push("colframe=tsbd".into());
    } else if let Some(bl) = color6(s.border_left.as_ref()) {
        defs.push_str(&format!("\\definecolor{{tsbd}}{{HTML}}{{{bl}}}\n"));
        opts.push(r"borderline west={2.25pt}{0pt}{tsbd}".to_string());
        opts.push("left=10pt".into());
    } else if s.divider {
        defs.push_str("\\definecolor{tsbd}{HTML}{CBD5E1}\n");
        opts.push(r"borderline south={1.5pt}{0pt}{tsbd}".to_string());
    }
    out_push_box(&defs, &opts.join(", "), &content)
}

fn out_push_box(defs: &str, opts: &str, content: &str) -> String {
    format!("{defs}\\begin{{tcolorbox}}[{opts}]\n{content}\n\\end{{tcolorbox}}\n")
}

fn render_heading(level: u8, runs: &[Run], align: Align, style: Option<&BlockStyle>) -> String {
    let sizes = [24.0_f64, 17.0, 14.0, 12.0];
    let sz = sizes[(level.clamp(1, 4) - 1) as usize];
    let sz_bp = format!("{sz}bp");
    let pitch_bp = format!("{:.2}bp", sz * 1.21);
    let above_bp = format!("{}bp", style.and_then(|s| s.space_before_pt).unwrap_or(12.0));
    let below_bp = format!("{}bp", style.and_then(|s| s.space_after_pt).unwrap_or(6.0));
    let cmd = ["section", "subsection", "subsubsection", "paragraph"][(level.clamp(1, 4) - 1) as usize];
    let plain = escape_latex(&plain_text(runs));
    let align_prefix = match align {
        Align::Center => r"\centering ",
        Align::Right => r"\raggedleft ",
        _ => "",
    };
    let body = render_runs(runs);

    let mut out = String::from(r"\phantomsection\addcontentsline{toc}{");
    out.push_str(cmd);
    out.push_str("}{");
    out.push_str(&plain);
    out.push_str("}\n");
    out.push_str(r"\ctexset{");
    out.push_str(cmd);
    out.push_str("={format={\\fontsize{");
    out.push_str(&sz_bp);
    out.push_str("}{");
    out.push_str(&pitch_bp);
    out.push_str(r"}\selectfont\bfseries}, beforeskip={");
    out.push_str(&above_bp);
    out.push_str("}, afterskip={");
    out.push_str(&below_bp);
    out.push_str(r"}}}");
    out.push('\n');
    out.push('\\');
    out.push_str(cmd);
    out.push_str("*{");
    out.push_str(align_prefix);
    out.push_str(&body);
    out.push_str("}\n");
    out
}

fn cell_latex_text(c: &crate::ast::Cell) -> String {
    let mut parts = Vec::new();
    for cb in &c.blocks {
        if let Block::Paragraph { align, runs, .. } = cb {
            let text = render_runs(runs);
            match align {
                Align::Center => parts.push(format!("{{\\centering {text}\\par}}")),
                Align::Right => parts.push(format!("{{\\raggedleft {text}\\par}}")),
                Align::Justify | Align::Left => parts.push(text),
            }
        }
    }
    let joined = parts.join("\n");
    if joined.trim().is_empty() { " ".into() } else { joined }
}

fn p_colspec(w_mm: f64, pitch_bp: &str) -> String {
    let w = format!("{w_mm:.2}mm");
    format!(">{{\\baselineskip={pitch_bp}\\relax\\raggedright}}p{{{w}}}")
}

fn render_table(rows: &[Row], three_line: bool, body_size: f64, text_mm: f64) -> String {
    let weights = super::column_weights(rows);
    let ncols = weights.len().max(1);
    let gap_mm_per_col = 3.4_f64;
    let gap_mm_total = ncols as f64 * gap_mm_per_col;
    let usable_mm = (text_mm - gap_mm_total - 2.0).max(20.0);
    let col_widths: Vec<f64> = constrained_col_widths_mm(rows, usable_mm, body_size, 8.0);
    let pitch_bp = format!("{:.2}bp", body_size * 1.22);

    let colspec = if three_line {
        col_widths
            .iter()
            .map(|w| p_colspec(*w, &pitch_bp))
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        let mut s = String::from("|");
        for w in &col_widths {
            s.push_str(&p_colspec(*w, &pitch_bp));
            s.push('|');
        }
        s
    };

    let mut body = String::from("\\setlength{\\tabcolsep}{4pt}\\renewcommand{\\arraystretch}{1.05}\n");
    body.push_str("\\begin{longtable}{");
    body.push_str(&colspec);
    body.push_str("}\n");

    let mk_cell = |c: &crate::ast::Cell, ri: usize| -> String {
        let span = c.col_span.unwrap_or(1).max(1) as usize;
        let mut color_cmd = String::new();
        if let Some(sh) = color6(c.shading.as_ref()) {
            color_cmd = format!(r"\cellcolor[HTML]{{{sh}}} ");
        } else if three_line && ri == 0 {
            color_cmd = r"\cellcolor[HTML]{F1F5F9} ".to_string();
        }
        let inner = cell_latex_text(c);
        let content = format!("{color_cmd}{inner}");
        if span > 1 {
            let span_sum: f64 = col_widths.iter().take(span).sum();
            let span_w = (span_sum + (span - 1) as f64 * gap_mm_per_col - 0.8).max(8.0);
            let ps = format!(">{{\\baselineskip={pitch_bp}\\relax\\raggedright}}p{{{span_w:.2}mm}}");
            let spec = if three_line { ps } else { format!("|{ps}|") };
            format!("\\multicolumn{{{span}}}{{{spec}}}{{{content}}}")
        } else {
            content
        }
    };

    for (ri, r) in rows.iter().enumerate() {
        let cells: Vec<String> = r.cells.iter().map(|c| mk_cell(c, ri)).collect();
        if three_line {
            if ri == 0 {
                body.push_str("\\toprule\n");
                body.push_str(&cells.join(" & "));
                body.push_str("\\tabularnewline[2pt]\n\\midrule\n");
                continue;
            }
            if ri == rows.len() - 1 {
                body.push_str(&cells.join(" & "));
                body.push_str("\\tabularnewline[2pt]\n\\bottomrule\n");
                continue;
            }
        } else if ri == 0 {
            body.push_str("\\hline\n");
        }
        body.push_str(&cells.join(" & "));
        body.push_str("\\tabularnewline \\hline\n");
    }
    body.push_str("\\end{longtable}\n\\par\n");
    body
}

fn render_list_group(g: &ListGroup<'_>) -> String {
    let env = if g.ordered { "enumerate" } else { "itemize" };
    let mut out = format!("\\begin{{{env}}}[leftmargin=20pt, itemsep=2pt, topsep=3pt, parsep=0pt]\n");
    for item in &g.items {
        out.push_str("\\item ");
        out.push_str(&render_runs(item.runs));
        out.push('\n');
        for sub in &item.children {
            out.push_str(&render_list_group(sub));
        }
    }
    out.push_str(&format!("\\end{{{env}}}\n"));
    out
}

fn sanitize_listing_body(code: &str) -> String {
    code.replace("\\end{lstlisting}", "end{lstlisting}")
}

fn render_extra(extra: &ExtraBlock) -> String {
    match extra {
        ExtraBlock::CodeBlock {
            code,
            language,
            caption,
        } => {
            let mut opt_args = Vec::new();
            if let Some(l) = language.as_deref() {
                let cleaned: String = l
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '+' || *c == '#')
                    .collect();
                let mapped = match cleaned.to_ascii_lowercase().as_str() {
                    "python" | "py" => Some("Python"),
                    "java" => Some("Java"),
                    "c" => Some("C"),
                    "c++" | "cpp" => Some("C++"),
                    "sql" => Some("SQL"),
                    "javascript" | "js" => Some("Java"),
                    "go" => Some("Go"),
                    _ => None,
                };
                if let Some(m) = mapped {
                    opt_args.push(format!("language={{{m}}}"));
                }
            }
            if let Some(cap) = caption.as_deref() {
                opt_args.push(format!("caption={{{}}}", escape_latex(cap)));
            }
            let opts = if opt_args.is_empty() {
                String::new()
            } else {
                format!("[{}]", opt_args.join(", "))
            };
            format!(
                "\\begin{{lstlisting}}{opts}\n{}\n\\end{{lstlisting}}\n",
                sanitize_listing_body(code)
            )
        }
        ExtraBlock::MathBlock {
            latex, display, ..
        } => {
            if display.unwrap_or(true) {
                format!("\\[\n{latex}\n\\]\n")
            } else {
                format!("${latex}$\n")
            }
        }
        ExtraBlock::Caption { text } => format!(
            "\\par\\vspace{{2bp}}{{\\centering\\small\\color[HTML]{{475569}} {}\\par}}\\vspace{{8bp}}\n",
            escape_latex(text)
        ),
        ExtraBlock::Toc => "\\tableofcontents\n\\newpage\n".to_string(),
        ExtraBlock::Raw { tex, .. } => {
            format!("\n{}\n", tex.clone().unwrap_or_default())
        }
    }
}

pub fn render_latex(
    doc: &Document,
    extra: &[ExtraBlock],
    opts: &RenderOptions,
    media_files: &BTreeMap<String, String>,
) -> String {
    let st = opts.style.normalized();
    let p = &doc.page;
    let mut out = String::new();
    out.push_str(r"\documentclass[UTF8,fontset=windows]{ctexart}");
    out.push('\n');
    out.push_str(r"\usepackage{xcolor,colortbl,graphicx,fancyhdr,longtable,booktabs,enumitem,lastpage,ragged2e,amsmath,listings}");
    out.push('\n');
    out.push_str(r"\usepackage[normalem]{ulem}");
    out.push('\n');
    out.push_str("\\usepackage{tcolorbox}\n\\tcbuselibrary{skins,breakable}\n");
    out.push_str(&format!(
        "\\usepackage[paperwidth={}mm,paperheight={}mm,top={}mm,bottom={}mm,left={}mm,right={}mm]{{geometry}}\n",
        p.width_mm, p.height_mm, p.margins_mm.top, p.margins_mm.right, p.margins_mm.bottom, p.margins_mm.left
    ));
    out.push_str("\\usepackage{draftwatermark}\n\\SetWatermarkAngle{-30}\n\\SetWatermarkLightness{0.92}\n\\SetWatermarkFontSize{44pt}\n");
    match p.watermark_text.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(wm) => out.push_str(&format!("\\SetWatermarkText{{{}}}\n", escape_latex(wm))),
        None => out.push_str("\\SetWatermarkText{}\n"),
    }
    out.push_str("\\usepackage{hyperref}\n\\hypersetup{colorlinks=true,linkcolor=black,urlcolor=blue,citecolor=blue,unicode=true}\n");
    out.push_str(&format!("\\setmainfont{{{}}}\n", safe_font_name(&st.western_font)));
    if st.cjk_font != "SimSun" {
        let cjk_name = safe_font_name(&st.cjk_font);
        out.push_str(&format!("\\setCJKmainfont[AutoFakeBold=2.5]{{{cjk_name}}}\n"));
    }
    out.push_str("\\setlength{\\parindent}{0pt}\n\\setlength{\\parskip}{0pt}\n\\setlength{\\headheight}{15pt}\n\\setlength{\\LTpre}{4pt}\n\\setlength{\\LTpost}{6pt}\n");
    out.push_str("\\pagestyle{fancy}\\fancyhf{}\\renewcommand{\\headrulewidth}{0pt}\\renewcommand{\\footrulewidth}{0pt}\n");
    if let Some(h) = p.header_text.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("\\fancyhead[C]{{\\color[HTML]{{475569}}\\small {}}}\n", escape_latex(h)));
    }
    let ftext = p.footer_text.as_deref().unwrap_or("").trim();
    if !ftext.is_empty() || p.show_page_numbers {
        let content = match (!ftext.is_empty(), p.show_page_numbers) {
            (true, true) => format!("{} \\quad \\thepage/\\pageref{{LastPage}}", escape_latex(ftext)),
            (true, false) => escape_latex(ftext),
            (false, true) => r"\thepage/\pageref{LastPage}".to_string(),
            _ => String::new(),
        };
        out.push_str(&format!("\\fancyfoot[C]{{{content}}}\n"));
    }
    if let Some(bg) = color6(p.background_color.as_ref()) {
        out.push_str(&format!("\\pagecolor[HTML]{{{bg}}}\n"));
    }

    out.push_str("\\ctexset{\n");
    let names = ["section", "subsection", "subsubsection", "paragraph"];
    let sizes = [24.0_f64, 17.0, 14.0, 12.0];
    for (i, name) in names.iter().enumerate() {
        let sz_bp = format!("{}bp", sizes[i]);
        let pitch_bp = format!("{:.2}bp", sizes[i] * 1.21);
        let runin = if i == 3 { ", runin=false" } else { "" };
        out.push_str(&format!(
            "  {name}={{format={{\\fontsize{{{sz_bp}}}{{{pitch_bp}}}\\selectfont\\bfseries}}, beforeskip={{12bp}}, afterskip={{6bp}}{runin}}},\n"
        ));
    }
    out.push_str("}\n\\setcounter{tocdepth}{4}\n");

    let body_sz_bp = format!("{}bp", st.body_font_size_pt);
    let body_pitch_bp = format!("{:.2}bp", st.body_font_size_pt * 1.29);
    out.push_str(&format!("\\AtBeginDocument{{\\fontsize{{{body_sz_bp}}}{{{body_pitch_bp}}}\\selectfont}}\n"));
    out.push_str(r"\lstset{basicstyle=\ttfamily\fontsize{9bp}{12bp}\selectfont, breaklines=true, columns=fullflexible, keepspaces=true, showstringspaces=false, frame=single, rulecolor=\color[HTML]{E2E8F0}, backgroundcolor=\color[HTML]{F8FAFC}, numbers=none}");
    out.push('\n');
    out.push_str("\\begin{document}\n");
    out.push_str(&format!("\\fontsize{{{body_sz_bp}}}{{{body_pitch_bp}}}\\selectfont\n"));

    if opts.include_toc && !doc.blocks.iter().any(|b| matches!(b, Block::Toc { .. })) {
        out.push_str("\\tableofcontents\n\\newpage\n");
    }

    let text_mm = (p.width_mm - p.margins_mm.left - p.margins_mm.right).max(30.0);
    for g in group_blocks(doc) {
        match g {
            Group::Block(b) => {
                let bs = block_style(doc, b.id());
                match b {
                    Block::Heading {
                        level, align, runs, ..
                    } => out.push_str(&render_heading(*level, runs, *align, bs)),
                    Block::Paragraph { align, runs, .. } => out.push_str(&render_paragraph(
                        runs,
                        *align,
                        bs,
                        st.body_font_size_pt,
                        st.bold_callouts,
                    )),
                    Block::ListItem { .. } => {}
                    Block::Table { rows, .. } => {
                        out.push_str(&render_table(
                            rows,
                            opts.three_line_tables(),
                            st.body_font_size_pt,
                            text_mm,
                        ));
                    }
                    Block::Image {
                        media_id,
                        width_px,
                        height_px,
                        align,
                        ..
                    } => {
                        if let Some(path) = media_files.get(media_id) {
                            let inc = format!(
                                "\\includegraphics[width={width_px:.2}bp,height={height_px:.2}bp]{{{path}}}"
                            );
                            let eff = align.unwrap_or(Align::Center);
                            match eff {
                                Align::Left => out.push_str(&format!(
                                    "\\par\\vspace{{4bp}}\\noindent{inc}\\par\\vspace{{4bp}}\n"
                                )),
                                Align::Right => out.push_str(&format!(
                                    "\\par\\vspace{{4bp}}{{\\raggedleft {inc}\\par}}\\vspace{{4bp}}\n"
                                )),
                                _ => out.push_str(&format!(
                                    "\\par\\vspace{{4bp}}{{\\centering {inc}\\par}}\\vspace{{4bp}}\n"
                                )),
                            }
                        }
                    }
                    Block::PageBreak { .. } => out.push_str("\\clearpage\n"),
                    Block::Toc {
                        depth,
                        page_break_after,
                        ..
                    } => {
                        let d = depth.unwrap_or(3).clamp(1, 6);
                        out.push_str(&format!(
                            "\\setcounter{{tocdepth}}{{{d}}}\n\\tableofcontents\n"
                        ));
                        if page_break_after.unwrap_or(true) {
                            out.push_str("\\clearpage\n");
                        }
                    }
                }
            }
            Group::List(g) => out.push_str(&render_list_group(&g)),
        }
    }

    for ex in extra {
        out.push_str(&render_extra(ex));
    }
    out.push_str("\\end{document}\n");
    out
}
