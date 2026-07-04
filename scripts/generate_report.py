#!/usr/bin/env python3
"""Generate the submission PDF from docs/report.md."""

from __future__ import annotations

import html
import re
from pathlib import Path

from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER, TA_JUSTIFY
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle, getSampleStyleSheet
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import (
    PageBreak,
    Paragraph,
    SimpleDocTemplate,
    Spacer,
    Table,
    TableStyle,
)

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "docs" / "report.md"
OUTPUT = ROOT / "output" / "pdf" / "RustVault实验报告.pdf"
FONT_PATH = Path("/System/Library/Fonts/Supplemental/Songti.ttc")


def inline(text: str) -> str:
    escaped = html.escape(text.strip())
    escaped = re.sub(r"`([^`]+)`", r"<font color='#000000'>\1</font>", escaped)
    escaped = re.sub(
        r"(https?://[^\s]+)",
        r"<link href='\1' color='#000000'>\1</link>",
        escaped,
    )
    return escaped


def footer(canvas, document) -> None:
    canvas.saveState()
    canvas.setFont("CN", 8)
    canvas.setFillColor(colors.black)
    canvas.drawString(22 * mm, 12 * mm, "RustVault 实验报告")
    canvas.drawRightString(188 * mm, 12 * mm, f"第 {document.page} 页")
    canvas.restoreState()


def build() -> None:
    pdfmetrics.registerFont(TTFont("CN", str(FONT_PATH), subfontIndex=6))
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    document = SimpleDocTemplate(
        str(OUTPUT),
        pagesize=A4,
        leftMargin=23 * mm,
        rightMargin=23 * mm,
        topMargin=22 * mm,
        bottomMargin=20 * mm,
        title="RustVault：基于内容寻址的增量备份工具",
        author="郭炜轩、徐慧镇",
    )
    styles = getSampleStyleSheet()
    title = ParagraphStyle(
        "TitleCN",
        parent=styles["Title"],
        fontName="CN",
        fontSize=22,
        leading=32,
        textColor=colors.black,
        alignment=TA_CENTER,
        spaceAfter=16 * mm,
    )
    subtitle = ParagraphStyle(
        "SubtitleCN",
        parent=styles["Normal"],
        fontName="CN",
        fontSize=12,
        leading=22,
        alignment=TA_CENTER,
        textColor=colors.black,
    )
    heading = ParagraphStyle(
        "HeadingCN",
        parent=styles["Heading1"],
        fontName="CN",
        fontSize=16,
        leading=23,
        textColor=colors.black,
        spaceBefore=8 * mm,
        spaceAfter=4 * mm,
        keepWithNext=True,
    )
    body = ParagraphStyle(
        "BodyCN",
        parent=styles["BodyText"],
        fontName="CN",
        fontSize=10.5,
        leading=18,
        alignment=TA_JUSTIFY,
        textColor=colors.black,
        spaceAfter=3 * mm,
    )
    bullet = ParagraphStyle(
        "BulletCN",
        parent=body,
        leftIndent=6 * mm,
        firstLineIndent=-4 * mm,
        bulletIndent=0,
        spaceAfter=1.5 * mm,
    )

    lines = SOURCE.read_text(encoding="utf-8").splitlines()
    story = [
        Spacer(1, 35 * mm),
        Paragraph(inline(lines[0].removeprefix("# ")), title),
        Spacer(1, 12 * mm),
        Paragraph("《Rust 编程语言与内存安全设计》课程大作业", subtitle),
        Spacer(1, 18 * mm),
        Paragraph("团队成员：郭炜轩（学号：________________）", subtitle),
        Paragraph("　　　　　徐慧镇（学号：________________）", subtitle),
        Spacer(1, 34 * mm),
        Paragraph("完成方式：双人项目", subtitle),
        Paragraph("日期：2026 年 7 月", subtitle),
        PageBreak(),
    ]

    index = 4
    paragraph_lines: list[str] = []

    def flush_paragraph() -> None:
        if paragraph_lines:
            story.append(Paragraph(inline(" ".join(paragraph_lines)), body))
            paragraph_lines.clear()

    while index < len(lines):
        line = lines[index]
        if line.startswith("## "):
            flush_paragraph()
            story.append(Paragraph(inline(line[3:]), heading))
        elif line.startswith("- "):
            flush_paragraph()
            story.append(Paragraph(inline(line[2:]), bullet, bulletText="•"))
        elif line.startswith("|"):
            flush_paragraph()
            rows = []
            while index < len(lines) and lines[index].startswith("|"):
                cells = [cell.strip() for cell in lines[index].strip("|").split("|")]
                if not all(set(cell) <= {"-", ":", " "} for cell in cells):
                    rows.append([Paragraph(inline(cell), body) for cell in cells])
                index += 1
            table = Table(rows, colWidths=[55 * mm, 105 * mm], repeatRows=1)
            table.setStyle(
                TableStyle(
                    [
                        ("BACKGROUND", (0, 0), (-1, 0), colors.white),
                        ("TEXTCOLOR", (0, 0), (-1, 0), colors.black),
                        ("GRID", (0, 0), (-1, -1), 0.5, colors.black),
                        ("VALIGN", (0, 0), (-1, -1), "MIDDLE"),
                        ("LEFTPADDING", (0, 0), (-1, -1), 7),
                        ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                        ("TOPPADDING", (0, 0), (-1, -1), 5),
                        ("BOTTOMPADDING", (0, 0), (-1, -1), 5),
                    ]
                )
            )
            story.extend([table, Spacer(1, 4 * mm)])
            continue
        elif line.strip():
            paragraph_lines.append(line.strip())
        else:
            flush_paragraph()
        index += 1
    flush_paragraph()
    document.build(story, onFirstPage=footer, onLaterPages=footer)
    print(OUTPUT)


if __name__ == "__main__":
    build()
