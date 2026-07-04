#!/usr/bin/env python3
"""Generate an editable Word version of the RustVault experiment report."""

from __future__ import annotations

import re
import sys
from pathlib import Path

from docx import Document
from docx.enum.section import WD_SECTION
from docx.enum.style import WD_STYLE_TYPE
from docx.enum.table import WD_CELL_VERTICAL_ALIGNMENT
from docx.enum.text import WD_ALIGN_PARAGRAPH, WD_BREAK, WD_TAB_ALIGNMENT
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from docx.shared import Mm, Pt, RGBColor

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "docs" / "report.md"
OUTPUT = ROOT / "output" / "docx" / "RustVault实验报告.docx"

# narrative_proposal preset with named course-report overrides:
# A4 page, 23 mm margins, all-black hierarchy, Songti typography.
FONT_WESTERN = "Songti SC"
FONT_EAST_ASIA = "宋体"
BLACK = RGBColor(0, 0, 0)


def set_font(run, *, size: float | None = None, bold: bool | None = None) -> None:
    run.font.name = FONT_WESTERN
    run.font.color.rgb = BLACK
    if size is not None:
        run.font.size = Pt(size)
    if bold is not None:
        run.bold = bold
    r_pr = run._element.get_or_add_rPr()
    r_fonts = r_pr.rFonts
    if r_fonts is None:
        r_fonts = OxmlElement("w:rFonts")
        r_pr.insert(0, r_fonts)
    r_fonts.set(qn("w:ascii"), FONT_WESTERN)
    r_fonts.set(qn("w:hAnsi"), FONT_WESTERN)
    r_fonts.set(qn("w:eastAsia"), FONT_EAST_ASIA)
    r_fonts.set(qn("w:cs"), FONT_WESTERN)


def set_style_font(style, *, size: float, bold: bool = False) -> None:
    style.font.name = FONT_WESTERN
    style.font.size = Pt(size)
    style.font.bold = bold
    style.font.color.rgb = BLACK
    r_pr = style.element.get_or_add_rPr()
    r_fonts = r_pr.rFonts
    if r_fonts is None:
        r_fonts = OxmlElement("w:rFonts")
        r_pr.insert(0, r_fonts)
    r_fonts.set(qn("w:ascii"), FONT_WESTERN)
    r_fonts.set(qn("w:hAnsi"), FONT_WESTERN)
    r_fonts.set(qn("w:eastAsia"), FONT_EAST_ASIA)
    r_fonts.set(qn("w:cs"), FONT_WESTERN)


def configure_styles(document: Document) -> None:
    styles = document.styles

    normal = styles["Normal"]
    set_style_font(normal, size=10.5)
    normal.paragraph_format.alignment = WD_ALIGN_PARAGRAPH.JUSTIFY
    normal.paragraph_format.space_before = Pt(0)
    normal.paragraph_format.space_after = Pt(4)
    normal.paragraph_format.line_spacing = 1.25
    normal.paragraph_format.widow_control = True

    heading = styles["Heading 1"]
    set_style_font(heading, size=16, bold=True)
    heading.paragraph_format.space_before = Pt(14)
    heading.paragraph_format.space_after = Pt(6)
    heading.paragraph_format.line_spacing = 1.2
    heading.paragraph_format.keep_with_next = True
    heading.paragraph_format.widow_control = True

    list_bullet = styles["List Bullet"]
    set_style_font(list_bullet, size=10.5)
    list_bullet.paragraph_format.left_indent = Mm(9.5)
    list_bullet.paragraph_format.first_line_indent = Mm(-4.9)
    list_bullet.paragraph_format.space_before = Pt(0)
    list_bullet.paragraph_format.space_after = Pt(2)
    list_bullet.paragraph_format.line_spacing = 1.25

    for name, size, alignment in (
        ("Report Title", 22, WD_ALIGN_PARAGRAPH.CENTER),
        ("Report Subtitle", 12, WD_ALIGN_PARAGRAPH.CENTER),
    ):
        if name not in styles:
            style = styles.add_style(name, WD_STYLE_TYPE.PARAGRAPH)
        else:
            style = styles[name]
        set_style_font(style, size=size)
        style.paragraph_format.alignment = alignment
        style.paragraph_format.space_before = Pt(0)
        style.paragraph_format.space_after = Pt(0)
        style.paragraph_format.line_spacing = 1.25


def configure_page(document: Document) -> None:
    section = document.sections[0]
    section.page_width = Mm(210)
    section.page_height = Mm(297)
    section.top_margin = Mm(23)
    section.bottom_margin = Mm(20)
    section.left_margin = Mm(23)
    section.right_margin = Mm(23)
    section.header_distance = Mm(10)
    section.footer_distance = Mm(10)


def add_page_field(paragraph) -> None:
    run = paragraph.add_run()
    set_font(run, size=8)
    begin = OxmlElement("w:fldChar")
    begin.set(qn("w:fldCharType"), "begin")
    instruction = OxmlElement("w:instrText")
    instruction.set(qn("xml:space"), "preserve")
    instruction.text = " PAGE "
    separate = OxmlElement("w:fldChar")
    separate.set(qn("w:fldCharType"), "separate")
    text = OxmlElement("w:t")
    text.text = "1"
    end = OxmlElement("w:fldChar")
    end.set(qn("w:fldCharType"), "end")
    run._r.extend([begin, instruction, separate, text, end])


def configure_footer(document: Document) -> None:
    section = document.sections[0]
    paragraph = section.footer.paragraphs[0]
    paragraph.alignment = WD_ALIGN_PARAGRAPH.LEFT
    paragraph.paragraph_format.space_before = Pt(0)
    paragraph.paragraph_format.space_after = Pt(0)
    paragraph.paragraph_format.tab_stops.add_tab_stop(
        Mm(164),
        WD_TAB_ALIGNMENT.RIGHT,
    )
    label = paragraph.add_run("RustVault 实验报告")
    set_font(label, size=8)
    tab_and_label = paragraph.add_run("\t第 ")
    set_font(tab_and_label, size=8)
    add_page_field(paragraph)
    suffix = paragraph.add_run(" 页")
    set_font(suffix, size=8)


def add_centered(document: Document, text: str, *, style: str, before: float = 0) -> None:
    paragraph = document.add_paragraph(style=style)
    paragraph.paragraph_format.space_before = Pt(before)
    run = paragraph.add_run(text)
    set_font(run, size=22 if style == "Report Title" else 12)


def add_cover(document: Document) -> None:
    add_centered(
        document,
        "RustVault：基于内容寻址的增量备份工具",
        style="Report Title",
        before=95,
    )
    add_centered(
        document,
        "《Rust 编程语言与内存安全设计》课程大作业",
        style="Report Subtitle",
        before=60,
    )
    add_centered(
        document,
        "团队成员：郭炜轩（学号：________________）",
        style="Report Subtitle",
        before=55,
    )
    add_centered(
        document,
        "　　　　　徐慧镇（学号：________________）",
        style="Report Subtitle",
        before=4,
    )
    add_centered(document, "完成方式：双人项目", style="Report Subtitle", before=75)
    add_centered(document, "日期：2026 年 7 月", style="Report Subtitle", before=4)
    paragraph = document.add_paragraph()
    paragraph.add_run().add_break(WD_BREAK.PAGE)


def add_inline_runs(paragraph, text: str, *, bold: bool = False) -> None:
    parts = re.split(r"(`[^`]+`)", text)
    for part in parts:
        if not part:
            continue
        is_code = part.startswith("`") and part.endswith("`")
        content = part[1:-1] if is_code else part
        run = paragraph.add_run(content)
        set_font(run, size=10.5, bold=bold or is_code)


def set_repeat_table_header(row) -> None:
    tr_pr = row._tr.get_or_add_trPr()
    header = OxmlElement("w:tblHeader")
    header.set(qn("w:val"), "true")
    tr_pr.append(header)


def apply_table_geometry(table, widths_dxa: list[int]) -> None:
    table.autofit = False
    tbl_pr = table._tbl.tblPr
    tbl_w = tbl_pr.first_child_found_in("w:tblW")
    if tbl_w is None:
        tbl_w = OxmlElement("w:tblW")
        tbl_pr.insert(0, tbl_w)
    tbl_w.set(qn("w:type"), "dxa")
    tbl_w.set(qn("w:w"), str(sum(widths_dxa)))

    tbl_ind = tbl_pr.first_child_found_in("w:tblInd")
    if tbl_ind is None:
        tbl_ind = OxmlElement("w:tblInd")
        tbl_pr.append(tbl_ind)
    tbl_ind.set(qn("w:type"), "dxa")
    tbl_ind.set(qn("w:w"), "120")

    layout = tbl_pr.first_child_found_in("w:tblLayout")
    if layout is None:
        layout = OxmlElement("w:tblLayout")
        tbl_pr.append(layout)
    layout.set(qn("w:type"), "fixed")

    grid = table._tbl.tblGrid
    for child in list(grid):
        grid.remove(child)
    for width in widths_dxa:
        column = OxmlElement("w:gridCol")
        column.set(qn("w:w"), str(width))
        grid.append(column)

    for row in table.rows:
        for index, cell in enumerate(row.cells):
            cell.width = width = widths_dxa[index]
            tc_pr = cell._tc.get_or_add_tcPr()
            tc_w = tc_pr.first_child_found_in("w:tcW")
            if tc_w is None:
                tc_w = OxmlElement("w:tcW")
                tc_pr.append(tc_w)
            tc_w.set(qn("w:type"), "dxa")
            tc_w.set(qn("w:w"), str(width))
            tc_mar = tc_pr.first_child_found_in("w:tcMar")
            if tc_mar is None:
                tc_mar = OxmlElement("w:tcMar")
                tc_pr.append(tc_mar)
            for side, margin in (("top", 90), ("bottom", 90), ("start", 120), ("end", 120)):
                node = tc_mar.find(qn(f"w:{side}"))
                if node is None:
                    node = OxmlElement(f"w:{side}")
                    tc_mar.append(node)
                node.set(qn("w:type"), "dxa")
                node.set(qn("w:w"), str(margin))


def add_data_table(document: Document, rows: list[list[str]]) -> None:
    table = document.add_table(rows=len(rows), cols=len(rows[0]))
    table.style = "Table Grid"
    for row_index, values in enumerate(rows):
        row = table.rows[row_index]
        if row_index == 0:
            set_repeat_table_header(row)
        for column_index, value in enumerate(values):
            cell = row.cells[column_index]
            cell.vertical_alignment = WD_CELL_VERTICAL_ALIGNMENT.CENTER
            paragraph = cell.paragraphs[0]
            paragraph.alignment = WD_ALIGN_PARAGRAPH.LEFT
            paragraph.paragraph_format.space_before = Pt(0)
            paragraph.paragraph_format.space_after = Pt(0)
            paragraph.paragraph_format.line_spacing = 1.1
            add_inline_runs(paragraph, value, bold=row_index == 0)
    apply_table_geometry(table, [3300, 6000])
    after = document.add_paragraph()
    after.paragraph_format.space_after = Pt(0)


def add_body(document: Document) -> None:
    lines = SOURCE.read_text(encoding="utf-8").splitlines()
    index = next(i for i, line in enumerate(lines) if line.startswith("## "))
    paragraph_lines: list[str] = []

    def flush_paragraph() -> None:
        if paragraph_lines:
            paragraph = document.add_paragraph(style="Normal")
            add_inline_runs(paragraph, " ".join(paragraph_lines))
            paragraph_lines.clear()

    while index < len(lines):
        line = lines[index]
        if line.startswith("## "):
            flush_paragraph()
            paragraph = document.add_paragraph(style="Heading 1")
            add_inline_runs(paragraph, line[3:], bold=True)
        elif line.startswith("- "):
            flush_paragraph()
            paragraph = document.add_paragraph(style="List Bullet")
            add_inline_runs(paragraph, line[2:])
        elif line.startswith("|"):
            flush_paragraph()
            rows: list[list[str]] = []
            while index < len(lines) and lines[index].startswith("|"):
                cells = [cell.strip() for cell in lines[index].strip("|").split("|")]
                if not all(set(cell) <= {"-", ":", " "} for cell in cells):
                    rows.append(cells)
                index += 1
            add_data_table(document, rows)
            continue
        elif line.strip():
            paragraph_lines.append(line.strip())
        else:
            flush_paragraph()
        index += 1
    flush_paragraph()


def build() -> None:
    document = Document()
    configure_page(document)
    configure_styles(document)
    configure_footer(document)
    add_cover(document)
    add_body(document)

    properties = document.core_properties
    properties.title = "RustVault：基于内容寻址的增量备份工具"
    properties.author = "郭炜轩、徐慧镇"
    properties.subject = "《Rust 编程语言与内存安全设计》课程大作业"
    properties.comments = "Editable Word version generated from docs/report.md"

    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    document.save(OUTPUT)
    print(OUTPUT)


if __name__ == "__main__":
    build()
