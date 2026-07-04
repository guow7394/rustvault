#!/usr/bin/env python3
"""Generate a narrated, under-three-minute RustVault demonstration video."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
WORK = ROOT / "tmp" / "video"
OUTPUT = ROOT / "output" / "video" / "RustVault演示视频.mp4"
WIDTH, HEIGHT = 1280, 720

FONT_REGULAR = "/Library/Fonts/Arial Unicode.ttf"
FONT_BOLD = "/System/Library/Fonts/STHeiti Medium.ttc"

SLIDES = [
    {
        "title": "RustVault",
        "subtitle": "基于内容寻址的增量备份工具",
        "lines": ["备份  •  历史快照  •  安全恢复  •  完整性校验", "Rust 课程大作业"],
        "narration": (
            "大家好，我的课程项目是 RustVault，一个基于内容哈希的增量备份工具。"
            "普通的全量目录复制会反复保存没有变化的文件，也不方便回到历史版本。"
            "RustVault 使用 SHA 二百五十六，让相同内容只保存一份，同时保留多个可恢复的快照。"
        ),
    },
    {
        "title": "1  设计与数据流",
        "subtitle": "可读、可验证的仓库格式",
        "lines": [
            "源目录  →  流式读取并计算 SHA-256",
            "             ├─ objects/ab/cdef…   唯一内容对象",
            "             └─ snapshots/<id>.json   目录快照",
            "",
            "临时文件 + 原子重命名保护配置、对象与快照元数据",
            "结构体和枚举描述格式，Result 与 ? 负责错误传播",
        ],
        "narration": (
            "仓库由配置、对象和快照三部分组成。程序用固定缓冲区流式读取文件，"
            "一边计算哈希，一边写入临时对象，因此不需要把大文件全部放进内存。"
            "对象路径由哈希决定，相同文件自然复用同一个对象。快照使用 JSON 记录相对路径、"
            "大小、修改时间和哈希。配置、对象和快照都通过临时文件与原子重命名落盘，"
            "降低程序中断时留下半份数据的概率。"
        ),
    },
    {
        "title": "2  首次备份与文件级去重",
        "subtitle": "4 个相同的 8 MiB 文件，只新增 1 个对象",
        "terminal": [
            "$ rustvault backup ./source --repo ./vault",
            "Snapshot: 20260702T130228.296701000Z",
            "Scanned files: 4",
            "New objects: 1",
            "Reused objects: 3",
            "Logical bytes: 33554432",
            "New bytes: 8388608",
            "Saved bytes: 25165824   # 75%",
        ],
        "narration": (
            "这里使用四个内容相同的八兆字节文件演示首次备份。backup 命令会自动初始化仓库。"
            "输出显示一共扫描四个文件，但只新增一个对象，另外三个直接复用。"
            "逻辑数据是三十二兆字节，实际新增八兆字节，因此首次备份就节省了百分之七十五的空间。"
            "空目录会单独进入快照，Unicode 文件名可以正常保存；符号链接则跳过并明确警告。"
        ),
    },
    {
        "title": "3  增量快照与恢复",
        "subtitle": "未修改内容零新增；新旧版本分别可恢复",
        "terminal": [
            "$ rustvault backup ./source --repo ./vault",
            "New objects: 0        Reused objects: 4",
            "",
            "$ rustvault list --repo ./vault",
            "20260702T130228.386759000Z   4 file(s)   ./source",
            "20260702T130228.296701000Z   4 file(s)   ./source",
            "",
            "$ rustvault restore <snapshot-id> ./restored --repo ./vault",
            "Restored files: 4",
        ],
        "narration": (
            "源目录没有变化时再次备份，新对象数量为零，四个文件全部复用。"
            "list 命令按时间倒序显示历史快照。restore 可以选择任意快照，"
            "所以即使源文件后来修改，旧版本和新版本仍然能分别恢复。"
            "恢复不是盲目复制：程序先验证格式版本和所有相对路径，再检查每个对象的大小与哈希。"
            "全部预检通过后才创建目标目录，而且非空目标会被拒绝，避免静默覆盖用户文件。"
        ),
    },
    {
        "title": "4  校验、安全性与自动化测试",
        "subtitle": "错误必须可见，损坏不能静默通过",
        "terminal": [
            "$ rustvault verify --repo ./vault",
            "Verified objects: 2",
            "Repository is healthy",
            "",
            "$ cargo test",
            "running 14 tests",
            "test result: ok. 14 passed; 0 failed",
        ],
        "lines": [
            "✓ 同长度内容篡改     ✓ 对象缺失与孤立对象",
            "✓ 路径穿越阻止       ✓ 非法格式与快照 ID",
            "✓ 不可读文件          ✓ Unicode、空目录、符号链接",
        ],
        "narration": (
            "verify 命令遍历仓库里的全部实际对象，重新计算哈希，并和对象路径及所有快照引用比较。"
            "它不仅能发现缺失对象，也能发现长度相同但内容被篡改的对象，以及中断备份留下的孤立对象。"
            "项目共有十四个端到端验收测试，覆盖去重、双版本恢复与逐文件哈希一致，"
            "还覆盖路径穿越、非法格式、不可读文件、Unicode 路径、空目录和符号链接等边界情况。"
        ),
    },
    {
        "title": "5  实验结果与总结",
        "subtitle": "小而完整：备份 → 快照 → 恢复 → 校验",
        "lines": [
            "首次备份       0.580 秒       新增 8 MiB",
            "未修改再备份   0.090 秒       新对象 0 个",
            "恢复并预检     0.018 秒",
            "仓库占用       8204 KiB       源数据 32768 KiB",
            "",
            "局限：完整文件粒度；暂不保存权限、扩展属性和符号链接",
            "未来：内容分块、压缩、加密、远程仓库与对象清理",
        ],
        "narration": (
            "在这组可复现实验中，首次备份耗时零点五八秒，未修改的第二次备份是零点零九秒，"
            "带哈希预检的恢复是零点零一八秒。三十二兆字节的重复数据只占用大约八兆字节仓库空间。"
            "RustVault 的目标不是替代成熟备份软件，而是用一个真实文件系统任务展示 Rust 的类型建模、"
            "所有权、trait、错误传播和可测试性。当前去重粒度是完整文件；未来可以继续加入分块、"
            "压缩、加密和远程存储。以上就是我的项目介绍，谢谢。"
        ),
    },
]


def font(path: str, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(path, size)


def fit_lines(draw: ImageDraw.ImageDraw, text: str, selected_font, width: int) -> list[str]:
    result: list[str] = []
    current = ""
    for character in text:
        candidate = current + character
        if current and draw.textbbox((0, 0), candidate, font=selected_font)[2] > width:
            result.append(current)
            current = character
        else:
            current = candidate
    if current:
        result.append(current)
    return result


def render_slide(index: int, slide: dict[str, object], destination: Path) -> None:
    image = Image.new("RGB", (WIDTH, HEIGHT), "#F7FAFC")
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, WIDTH, 14), fill="#1B6A96")
    draw.rectangle((0, HEIGHT - 52, WIDTH, HEIGHT), fill="#123B5D")
    draw.rectangle((0, HEIGHT - 52, int(WIDTH * (index + 1) / len(SLIDES)), HEIGHT - 45), fill="#39A9DB")

    title_font = font(FONT_BOLD, 42 if index else 64)
    subtitle_font = font(FONT_REGULAR, 25 if index else 34)
    body_font = font(FONT_REGULAR, 26)
    code_font = font(FONT_REGULAR, 23)
    footer_font = font(FONT_REGULAR, 17)

    if index == 0:
        y = 155
        title = str(slide["title"])
        title_width = draw.textbbox((0, 0), title, font=title_font)[2]
        draw.text(((WIDTH - title_width) / 2, y), title, font=title_font, fill="#123B5D")
        y += 100
        subtitle = str(slide["subtitle"])
        subtitle_width = draw.textbbox((0, 0), subtitle, font=subtitle_font)[2]
        draw.text(((WIDTH - subtitle_width) / 2, y), subtitle, font=subtitle_font, fill="#1B6A96")
        y += 105
        for line in slide.get("lines", []):
            line_width = draw.textbbox((0, 0), line, font=body_font)[2]
            draw.text(((WIDTH - line_width) / 2, y), line, font=body_font, fill="#475467")
            y += 62
    else:
        draw.text((72, 55), str(slide["title"]), font=title_font, fill="#123B5D")
        draw.text((75, 118), str(slide["subtitle"]), font=subtitle_font, fill="#1B6A96")
        y = 185
        if "terminal" in slide:
            terminal = list(slide["terminal"])
            terminal_height = 34 * len(terminal) + 38
            draw.rounded_rectangle((70, y, 1210, y + terminal_height), radius=18, fill="#17212B")
            for line in terminal:
                color = "#7ED6A5" if str(line).startswith("$") else "#E7EEF4"
                draw.text((98, y + 20), str(line), font=code_font, fill=color)
                y += 34
            y += 42
        for line in slide.get("lines", []):
            if not line:
                y += 18
                continue
            for wrapped in fit_lines(draw, str(line), body_font, 1110):
                draw.text((84, y), wrapped, font=body_font, fill="#243746")
                y += 43

    draw.text((75, HEIGHT - 36), "《Rust 编程语言与内存安全设计》课程大作业", font=footer_font, fill="#EAF2F8")
    page = f"{index + 1} / {len(SLIDES)}"
    page_width = draw.textbbox((0, 0), page, font=footer_font)[2]
    draw.text((WIDTH - 75 - page_width, HEIGHT - 36), page, font=footer_font, fill="#EAF2F8")
    image.save(destination, quality=95)


def run(command: list[str]) -> None:
    subprocess.run(command, check=True)


def duration(path: Path) -> float:
    result = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            str(path),
        ],
        check=True,
        capture_output=True,
        text=True,
    )
    return float(result.stdout.strip())


def build() -> None:
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    segment_paths: list[Path] = []

    for index, slide in enumerate(SLIDES):
        image_path = WORK / f"slide-{index + 1}.png"
        audio_path = WORK / f"narration-{index + 1}.aiff"
        segment_path = WORK / f"segment-{index + 1}.mp4"
        render_slide(index, slide, image_path)
        run([
            "say",
            "-v",
            "Tingting",
            "-r",
            "225",
            "-o",
            str(audio_path),
            str(slide["narration"]),
        ])
        segment_duration = duration(audio_path) + 0.7
        fade_out = max(0.0, segment_duration - 0.35)
        run([
            "ffmpeg",
            "-y",
            "-loglevel",
            "error",
            "-loop",
            "1",
            "-i",
            str(image_path),
            "-i",
            str(audio_path),
            "-vf",
            f"fade=t=in:st=0:d=0.25,fade=t=out:st={fade_out:.3f}:d=0.25",
            "-af",
            "apad=pad_dur=0.7",
            "-t",
            f"{segment_duration:.3f}",
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-tune",
            "stillimage",
            "-pix_fmt",
            "yuv420p",
            "-r",
            "30",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-ar",
            "44100",
            str(segment_path),
        ])
        segment_paths.append(segment_path)

    concat_file = WORK / "segments.txt"
    concat_file.write_text(
        "".join(f"file '{segment.as_posix()}'\n" for segment in segment_paths),
        encoding="utf-8",
    )
    run([
        "ffmpeg",
        "-y",
        "-loglevel",
        "error",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        str(concat_file),
        "-c",
        "copy",
        "-movflags",
        "+faststart",
        str(OUTPUT),
    ])
    total = duration(OUTPUT)
    if total > 180:
        raise RuntimeError(f"generated video is too long: {total:.1f} seconds")
    print(f"{OUTPUT}\nDuration: {total:.1f} seconds")


if __name__ == "__main__":
    build()
