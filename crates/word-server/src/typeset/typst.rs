use super::{
    ExtraBlock, Group, ListGroup, RenderOptions, block_style, color6,
    extra_latex_math_to_typst, group_blocks, line_spacing_mult,
};
use crate::ast::{Align, Block, BlockStyle, Document, Row, Run};
use std::collections::BTreeMap;

pub fn typst_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn escape_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' | '*' | '_' | '#' | '`' | '$' | '<' | '>' | '@' | '[' | ']' | '+' | '=' | '~'
            | '"' | '/' | '-' => {
                out.push('\\');
                out.push(ch);
            }
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn rgb_arg(hex: &str) -> String {
    format!("rgb(\"#{hex}\")")
}

fn resolve_font_name(name: &str) -> &str {
    match name.trim() {
        "宋体" => "SimSun",
        "黑体" => "SimHei",
        "微软雅黑" => "Microsoft YaHei",
        "楷体" => "KaiTi",
        "仿宋" => "FangSong",
        "新宋体" => "NSimSun",
        other => other,
    }
}

fn wrap_parens(expr: &str) -> String {
    format!("({expr})")
}

fn to_markup(code_expr: &str) -> String {
    if code_expr.is_empty() || code_expr == "[]" {
        String::new()
    } else {
        format!("#{code_expr}")
    }
}

fn render_run_expr_with_force(r: &Run, force_bold: bool) -> String {
    let inner = format!("[{}]", escape_markup(&r.text));
    let mut expr = wrap_parens(&inner);
    let is_bold = force_bold || r.bold.unwrap_or(false);
    if is_bold {
        expr = format!("strong({expr})");
    }
    if r.italic.unwrap_or(false) {
        expr = format!("emph({expr})");
    }
    if r.underline.unwrap_or(false) {
        expr = format!("underline({expr})");
    }
    if r.strike.unwrap_or(false) {
        expr = format!("strike({expr})");
    }
    if let Some(va) = r.vert_align.as_deref() {
        match va {
            "superscript" | "super" => expr = format!("super({expr})"),
            "subscript" | "sub" => expr = format!("sub({expr})"),
            _ => {}
        }
    }
    let mut params: Vec<String> = Vec::new();
    let stroke_hex = color6(r.color.as_ref()).unwrap_or_else(|| "000000".to_string());
    if is_bold {
        params.push(format!(
            "stroke: (thickness: 0.24pt, paint: {})",
            rgb_arg(&stroke_hex)
        ));
    }
    if let Some(c) = color6(r.color.as_ref()) {
        params.push(format!("fill: {}", rgb_arg(&c)));
    }
    if let Some(sz) = r.font_size_pt.filter(|v| v.is_finite() && *v > 0.0) {
        params.push(format!("size: {sz}pt"));
    }
    if let Some(ff) = r.font_family.as_deref().filter(|s| !s.trim().is_empty()) {
        let mapped = resolve_font_name(ff);
        let fam_list = if mapped == ff.trim() {
            format!("({}, )", typst_str(mapped))
        } else {
            format!("({}, \"SimSun\")", typst_str(mapped))
        };
        params.push(format!("font: {fam_list}"));
    }
    if !params.is_empty() {
        expr = format!("text({expr}, {})", params.join(", "));
    }
    if let Some(hl) = color6(r.highlight.as_ref()) {
        expr = format!("box({expr}, fill: {}, inset: (x: 1pt, y: 1pt))", rgb_arg(&hl));
    }
    if let Some(link) = r.link.as_deref().filter(|s| !s.trim().is_empty()) {
        expr = format!("link({}, {expr})", typst_str(link));
    }
    expr
}

fn render_runs_expr(runs: &[Run]) -> String {
    let parts: Vec<String> = runs.iter().map(|r| render_run_expr_with_force(r, false)).collect();
    if parts.is_empty() {
        "[]".to_string()
    } else {
        format!("({})", parts.join(" + "))
    }
}

fn align_expr(expr: &str, align: Align) -> String {
    match align {
        Align::Center => format!("align(center, {expr})"),
        Align::Right => format!("align(right, {expr})"),
        _ => expr.to_string(),
    }
}

fn render_runs_markup_with_force(runs: &[Run], force_bold: bool) -> String {
    let mut out = String::new();
    for r in runs {
        if r.text.is_empty() && r.link.is_none() {
            continue;
        }
        out.push('#');
        out.push_str(&render_run_expr_with_force(r, force_bold && r.bold.unwrap_or(true)));
    }
    out
}

fn render_paragraph_like(
    runs: &[Run],
    align: Align,
    style: Option<&BlockStyle>,
    body_size: f64,
    bold_callouts: bool,
) -> String {
    let mult = line_spacing_mult(style);
    let leading_em = (mult * 1.2914 - 0.6836).max(0.05);
    let leading_pt = leading_em * body_size;

    let mut par_params = vec![
        format!("leading: {leading_em:.3}em"),
        format!("spacing: {:.2}pt", leading_pt + style.and_then(|s| s.space_after_pt).unwrap_or(3.0)),
    ];
    match align {
        Align::Justify => par_params.push("justify: true".into()),
        _ => par_params.push("justify: false".into()),
    }
    if let Some(s) = style
        && let Some(chars) = s.first_line_indent_chars.filter(|c| c.is_finite() && *c > 0.0)
    {
        let all_flag = s.first_line_indent_all.unwrap_or(true);
        par_params.push(format!("first-line-indent: (amount: {chars}em, all: {all_flag})"));
    }

    let has_box_style = style.is_some_and(|s| {
        s.shading.is_some() || s.border_left.is_some() || s.border_box.is_some() || s.divider
    });
    let has_left_indent = style.and_then(|s| s.indent_level).unwrap_or(0) > 0;
    let force_bold = bold_callouts && has_box_style;

    // Plain paragraphs use native Typst paragraph flow (no #block wrapper), because wrapping each
    // paragraph in #block strips inter-line leading and collapses paragraph gaps (~10pt).
    if !has_box_style && !has_left_indent {
        let body = render_runs_markup_with_force(runs, false);
        return format!(
            "\n#set par({})\n{}\n",
            par_params.join(", "),
            wrap_align_markup(&body, align)
        );
    }

    let mut inner_markup = wrap_align_markup(&render_runs_markup_with_force(runs, force_bold), align);
    if let Some(s) = style
        && let Some(lvl) = s.indent_level.filter(|l| *l > 0)
    {
        let pts = (lvl.min(6) as u32) * 21;
        inner_markup = format!("#pad(left: {pts}pt)[{inner_markup}]");
    }

    let mut bparams = vec!["width: 100%".to_string()];
    if let Some(s) = style {
        let mut inset_parts: Vec<String> = Vec::new();
        if let Some(bb) = color6(s.border_box.as_ref()) {
            bparams.push(format!("stroke: (thickness: 0.75pt, paint: {})", rgb_arg(&bb)));
            inset_parts.push("x: 8pt".into());
            inset_parts.push("y: 6pt".into());
        } else if let Some(bl) = color6(s.border_left.as_ref()) {
            bparams.push(format!("stroke: (left: 2.25pt + {})", rgb_arg(&bl)));
            inset_parts.push("left: 10pt".into());
            inset_parts.push("y: 5pt".into());
        } else if s.divider {
            bparams.push(format!("stroke: (bottom: 1.5pt + {})", rgb_arg("CBD5E1")));
            inset_parts.push("bottom: 4pt".into());
        }
        if let Some(sh) = color6(s.shading.as_ref()) {
            bparams.push(format!("fill: {}", rgb_arg(&sh)));
            if inset_parts.is_empty() {
                inset_parts.push("x: 6pt".into());
                inset_parts.push("y: 4pt".into());
            }
        }
        if !inset_parts.is_empty() {
            bparams.push(format!("inset: ({})", inset_parts.join(", ")));
        }
        bparams.push(format!("above: {}pt", s.space_before_pt.unwrap_or(6.0)));
        bparams.push(format!("below: {}pt", s.space_after_pt.unwrap_or(6.0)));
    }

    format!(
        "#block({})[\n#set par({})\n{}\n]\n",
        bparams.join(", "),
        par_params.join(", "),
        inner_markup
    )
}

fn wrap_align_markup(inner: &str, align: Align) -> String {
    match align {
        Align::Center => format!("#align(center)[{inner}]"),
        Align::Right => format!("#align(right)[{inner}]"),
        _ => inner.to_string(),
    }
}

fn render_heading(level: u8, runs: &[Run], align: Align, _style: Option<&BlockStyle>) -> String {
    let mut sizes = Vec::new();
    let mut text_runs = 0usize;
    for r in runs {
        if r.text.trim().is_empty() {
            continue;
        }
        text_runs += 1;
        if let Some(sz) = r.font_size_pt.filter(|v| v.is_finite() && *v > 0.0) {
            sizes.push(sz);
        }
    }
    let uniform_sz = if text_runs > 0 && sizes.len() == text_runs {
        let first = sizes[0];
        if sizes.iter().all(|s| (*s - first).abs() < 1e-6) {
            Some(first)
        } else {
            None
        }
    } else {
        None
    };

    if let Some(sz) = uniform_sz {
        let mut clean = runs.to_vec();
        for r in &mut clean {
            r.font_size_pt = None;
        }
        let heading_call = format!(
            "heading(level: {level}, numbering: none, outlined: true)[{}]",
            to_markup(&render_runs_expr(&clean))
        );
        let aligned = match align {
            Align::Center => format!("align(center, {heading_call})"),
            Align::Right => format!("align(right, {heading_call})"),
            _ => heading_call,
        };
        return format!(
            "#{{\nshow heading.where(level: {level}): set text(size: {sz:.2}pt)\n{aligned}\n}}\n"
        );
    }

    let heading_markup = format!(
        "#heading(level: {level}, numbering: none, outlined: true)[{}]",
        to_markup(&render_runs_expr(runs))
    );
    match align {
        Align::Center => format!("#align(center)[\n{heading_markup}\n]\n"),
        Align::Right => format!("#align(right)[\n{heading_markup}\n]\n"),
        _ => format!("{heading_markup}\n"),
    }
}

fn cell_body_markup(c: &crate::ast::Cell) -> String {
    let mut parts = Vec::new();
    for cb in &c.blocks {
        if let Block::Paragraph { align, runs, .. } = cb {
            parts.push(to_markup(&align_expr(&render_runs_expr(runs), *align)));
        }
    }
    let joined = parts.join("\n");
    if joined.trim().is_empty() {
        " ".to_string()
    } else {
        joined
    }
}

const SMALL_TABLE_MAX_ROWS: usize = 14;

fn is_table_caption(runs: &[Run]) -> bool {
    let text: String = runs.iter().map(|r| r.text.as_str()).collect();
    let t = text.trim();
    t.starts_with('表') && t.chars().count() <= 60
}

fn table_keep_together(rows_len: usize, explicit: Option<bool>) -> bool {
    explicit.unwrap_or(rows_len <= SMALL_TABLE_MAX_ROWS)
}

fn table_call_markup(
    rows: &[Row],
    three_line: bool,
    text_mm: f64,
    body_size: f64,
    repeat_header: bool,
) -> String {
    let avail_mm = (text_mm - 2.0).max(20.0);
    let widths = super::constrained_col_widths_mm(rows, avail_mm, body_size, 7.5);
    let cols_spec = widths.iter().map(|w| format!("{w:.2}mm")).collect::<Vec<_>>().join(", ");
    let mut chunks: Vec<Vec<String>> = Vec::new();
    for (ri, r) in rows.iter().enumerate() {
        let mut row_cells = Vec::new();
        for c in &r.cells {
            let span = c.col_span.unwrap_or(1).max(1) as usize;
            let mut cp = Vec::new();
            if c.valign != crate::ast::VAlign::Center {
                cp.push(format!("align: {}", c.valign.typst()));
            }
            if span > 1 {
                cp.push(format!("colspan: {span}"));
            }
            if let Some(sh) = color6(c.shading.as_ref()) {
                cp.push(format!("fill: {}", rgb_arg(&sh)));
            } else if three_line && ri == 0 {
                cp.push(format!("fill: {}", rgb_arg("F1F5F9")));
            }
            let body = cell_body_markup(c);
            if cp.is_empty() {
                row_cells.push(format!("[{body}]"));
            } else {
                row_cells.push(format!("table.cell({})[{body}]", cp.join(", ")));
            }
        }
        chunks.push(row_cells);
    }

    if three_line {
        let top_hline = format!("table.hline(stroke: 1.5pt + {})", rgb_arg("1E293B"));
        let mid_hline = format!("table.hline(stroke: 0.75pt + {})", rgb_arg("475569"));
        let bot_hline = format!("table.hline(stroke: 1.5pt + {})", rgb_arg("1E293B"));
        let mut items = Vec::new();
        if repeat_header {
            if let Some(first) = chunks.first() {
                let mut h = vec![top_hline.clone()];
                h.extend(first.iter().cloned());
                h.push(mid_hline.clone());
                items.push(format!("table.header(\n{}\n)", h.join(",\n")));
            }
            for chunk in chunks.iter().skip(1) {
                items.extend(chunk.iter().cloned());
            }
            items.push(bot_hline);
        } else {
            items.push(top_hline);
            for (ri, chunk) in chunks.iter().enumerate() {
                items.extend(chunk.iter().cloned());
                if ri == 0 {
                    items.push(mid_hline.clone());
                }
            }
            items.push(bot_hline);
        }
        return format!(
            "#table(columns: ({cols_spec}), stroke: none, inset: (x: 4.5pt, y: 3.5pt), align: left + horizon,\n{}\n)\n",
            items.join(",\n")
        );
    }

    let mut items = Vec::new();
    if let Some(first) = chunks.first().filter(|c| !c.is_empty()) {
        items.push(format!("table.header(\n{}\n)", first.join(",\n")));
    }
    for chunk in chunks.iter().skip(1) {
        items.extend(chunk.iter().cloned());
    }
    format!(
        "#table(columns: ({cols_spec}), stroke: 0.5pt + {}, inset: (x: 4.5pt, y: 3.5pt), align: left + horizon,\n{}\n)\n",
        rgb_arg("94A3B8"),
        items.join(",\n")
    )
}

fn render_list_group(g: &ListGroup<'_>) -> String {
    let fname = if g.ordered { "enum" } else { "list" };
    let mut items = Vec::new();
    for item in &g.items {
        let mut content = to_markup(&render_runs_expr(item.runs));
        if let Some(st) = item.style
            && let Some(sh) = color6(st.shading.as_ref())
        {
            content = format!("#box(fill: {})[{content}]", rgb_arg(&sh));
        }
        for sub in &item.children {
            if !content.is_empty() {
                content.push(' ');
            }
            content.push_str(&render_list_group(sub));
        }
        if content.is_empty() {
            content.push(' ');
        }
        items.push(format!("[{content}]"));
    }
    format!("#{fname}({})", items.join(", "))
}

fn render_extra(extra: &ExtraBlock) -> String {
    match extra {
        ExtraBlock::CodeBlock {
            code,
            language,
            caption,
        } => {
            let lang = language.as_deref().unwrap_or("");
            let raw = format!(
                "raw(block: true, lang: {}, {})",
                typst_str(lang),
                typst_str(code)
            );
            let cap = caption
                .as_ref()
                .map(|c| {
                    format!(
                        "#align(center)[#text(size: 9pt, fill: rgb(\"#64748B\"))[{}]]",
                        escape_markup(c)
                    )
                })
                .unwrap_or_default();
            format!(
                "#block(width: 100%, above: 8pt, below: 8pt, fill: rgb(\"#F8FAFC\"), inset: 8pt, radius: 4pt)[\n#{raw}\n{cap}\n]\n"
            )
        }
        ExtraBlock::MathBlock {
            latex,
            typst,
            display,
        } => {
            let body = typst
                .clone()
                .unwrap_or_else(|| extra_latex_math_to_typst(latex));
            let _ = display;
            format!("#block(width: 100%, above: 6pt, below: 6pt)[\n$\n{body}\n$\n]\n")
        }
        ExtraBlock::Caption { text } => format!(
            "#block(width: 100%, above: 2pt, below: 10pt)[\n#align(center)[#text(size: 9.5pt, fill: rgb(\"#475569\"))[{}]]\n]\n",
            escape_markup(text)
        ),
        ExtraBlock::Toc => "#outline(title: [目录], depth: 4)\n#pagebreak()\n".to_string(),
        ExtraBlock::Raw { typst, .. } => {
            format!("\n{}\n", typst.clone().unwrap_or_default())
        }
    }
}

pub fn render_typst(
    doc: &Document,
    extra: &[ExtraBlock],
    opts: &RenderOptions,
    media_files: &BTreeMap<String, String>,
) -> String {
    let st = opts.style.normalized();
    let mut out = String::new();
    let p = &doc.page;
    let mut page_args = vec![
        format!("width: {}mm", p.width_mm),
        format!("height: {}mm", p.height_mm),
        format!(
            "margin: (top: {}mm, right: {}mm, bottom: {}mm, left: {}mm)",
            p.margins_mm.top, p.margins_mm.right, p.margins_mm.bottom, p.margins_mm.left
        ),
    ];
    if let Some(bg) = color6(p.background_color.as_ref()) {
        page_args.push(format!("fill: {}", rgb_arg(&bg)));
    }
    if let Some(h) = p.header_text.as_deref().filter(|s| !s.trim().is_empty()) {
        page_args.push(format!(
            "header: align(center)[#text(size: 9pt, fill: rgb(\"#475569\"))[{}]]",
            escape_markup(h)
        ));
    }
    let ftext = p.footer_text.as_deref().unwrap_or("").trim();
    if !ftext.is_empty() || p.show_page_numbers {
        let content = match (!ftext.is_empty(), p.show_page_numbers) {
            (true, true) => {
                format!("{} · #counter(page).display(\"1 / 1\")", escape_markup(ftext))
            }
            (true, false) => escape_markup(ftext),
            (false, true) => "#counter(page).display(\"1 / 1\")".to_string(),
            _ => String::new(),
        };
        page_args.push(format!("footer: context align(center)[{content}]"));
    }
    if let Some(wm) = p.watermark_text.as_deref().filter(|s| !s.trim().is_empty()) {
        page_args.push(format!(
            "background: align(center + horizon)[#rotate(-30deg)[#text(size: 44pt, fill: rgb(\"#00000018\"))[{}]]]",
            escape_markup(wm)
        ));
    }
    out.push_str(&format!("#set page({})\n", page_args.join(", ")));
    out.push_str(&format!(
        "#set text(font: ({}, {}), size: {}pt, lang: \"zh\")\n",
        typst_str(&st.western_font),
        typst_str(&st.cjk_font),
        st.body_font_size_pt
    ));
    out.push_str(&format!(
        "#set par(leading: {}em, justify: false)\n",
        1.2914 - 0.6836
    ));
    out.push_str("#set heading(numbering: none)\n");
    let h_sizes = [18.0_f64, 14.0, 12.0, 10.5];
    for (i, sz) in h_sizes.iter().enumerate() {
        out.push_str(&format!(
            "#show heading.where(level: {}): set text(font: ({}, \"SimHei\"), size: {sz}pt, weight: \"bold\")\n",
            i + 1,
            typst_str(&st.western_font)
        ));
    }

    if opts.include_toc && !doc.blocks.iter().any(|b| matches!(b, Block::Toc { .. })) {
        out.push_str("#outline(title: [目录], depth: 4)\n#pagebreak()\n");
    }

    let text_mm = p.width_mm - p.margins_mm.left - p.margins_mm.right;
    let groups = group_blocks(doc);
    let mut gi = 0usize;
    while gi < groups.len() {
        let mut advance = 1usize;
        match &groups[gi] {
            Group::Block(b) => {
                let bs = block_style(doc, b.id());
                match b {
                    Block::Heading {
                        level, align, runs, ..
                    } => out.push_str(&render_heading(*level, runs, *align, bs)),
                    Block::Paragraph { align, runs, .. } => {
                        let next_table = if is_table_caption(runs) {
                            groups.get(gi + 1).and_then(|ng| match ng {
                                Group::Block(nb) => match nb {
                                    Block::Table { rows, keep_together, .. } => {
                                        Some((rows.as_slice(), *keep_together))
                                    }
                                    _ => None,
                                },
                                _ => None,
                            })
                        } else {
                            None
                        };
                        if let Some((rows, tbl_keep)) = next_table {
                            let keep_tbl = table_keep_together(rows.len(), tbl_keep);
                            let table_call = table_call_markup(
                                rows,
                                opts.three_line_tables(),
                                text_mm,
                                st.body_font_size_pt,
                                !keep_tbl,
                            );
                            let cap_body = render_runs_markup_with_force(runs, false);
                            let cap_markup = wrap_align_markup(&cap_body, *align);
                            if keep_tbl {
                                out.push_str(&format!(
                                    "#block(width: 100%, breakable: false, above: 8pt, below: 8pt)[\n#set par(leading: 0.6em, spacing: 4pt, justify: false)\n{cap_markup}\n{table_call}]\n"
                                ));
                            } else {
                                out.push_str(&format!(
                                    "#block(width: 100%, sticky: true, above: 8pt, below: 0pt)[\n#set par(leading: 0.6em, spacing: 4pt, justify: false)\n{cap_markup}\n]\n#block(width: 100%, breakable: true, above: 4pt, below: 8pt)[\n{table_call}]\n"
                                ));
                            }
                            advance = 2;
                        } else {
                            out.push_str(&render_paragraph_like(
                                runs,
                                *align,
                                bs,
                                st.body_font_size_pt,
                                st.bold_callouts,
                            ));
                        }
                    }
                    Block::ListItem { .. } => {}
                    Block::Table { rows, keep_together, .. } => {
                        let keep_tbl = table_keep_together(rows.len(), *keep_together);
                        let table_call = table_call_markup(
                            rows,
                            opts.three_line_tables(),
                            text_mm,
                            st.body_font_size_pt,
                            !keep_tbl,
                        );
                        let bp = if keep_tbl {
                            "width: 100%, breakable: false, above: 8pt, below: 8pt"
                        } else {
                            "width: 100%, breakable: true, above: 8pt, below: 8pt"
                        };
                        let mut t = format!("#block({bp})[\n{table_call}]\n");
                        if let Some(s) = bs {
                            if let Some(before) = s.space_before_pt {
                                t = format!("#v({before}pt)\n{t}");
                            }
                            if let Some(after) = s.space_after_pt {
                                t.push_str(&format!("#v({after}pt)\n"));
                            }
                        }
                        out.push_str(&t);
                    }
                    Block::Image {
                        media_id,
                        width_px,
                        height_px,
                        alt,
                        align,
                        ..
                    } => {
                        if let Some(path) = media_files.get(media_id) {
                            let wpt = width_px * 0.75;
                            let hpt = height_px * 0.75;
                            let eff_align = align.unwrap_or(Align::Center);
                            let img_markup = format!(
                                "#image({}, width: {:.2}pt, height: {:.2}pt, fit: \"stretch\", alt: {})",
                                typst_str(path),
                                wpt,
                                hpt,
                                typst_str(alt)
                            );
                            let aligned = wrap_align_markup(&img_markup, eff_align);
                            out.push_str(&format!(
                                "#block(width: 100%, above: 4pt, below: 4pt)[{aligned}]\n"
                            ));
                        }
                    }
                    Block::PageBreak { .. } => out.push_str("#pagebreak()\n"),
                    Block::Toc {
                        title,
                        depth,
                        page_break_after,
                        ..
                    } => {
                        let t = title
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("目录");
                        let d = depth.unwrap_or(3).clamp(1, 6);
                        out.push_str(&format!(
                            "#outline(title: [{}], depth: {})\n",
                            escape_markup(t),
                            d
                        ));
                        if page_break_after.unwrap_or(true) {
                            out.push_str("#pagebreak()\n");
                        }
                    }
                }
            }
            Group::List(g) => {
                out.push_str(&render_list_group(g));
                out.push('\n');
            }
        }
        gi += advance;
    }

    for ex in extra {
        out.push_str(&render_extra(ex));
    }
    out
}
