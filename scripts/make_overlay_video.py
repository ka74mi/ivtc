#!/usr/bin/env python3
"""24p の映像を 3:2 テレシネし、30i のテロップとロゴを合成した MPEG-2 TS を作る。

テレシネ後のフィールド (59.94 fps) ごとに文字を動かして重ねる。下の絵の 3:2 の並びは
変えないため、入力の映像を `ivtc-cli score` の正解にそのまま使える。
"""

import argparse
import shutil
import subprocess
import tempfile
from pathlib import Path

# 映像のビットレート、最大レート、プロファイルのレベル、多重化レート
PRESETS = {
    1920: ("18.8M", "24M", "high", "26000000"),
    1440: ("11.2M", "15M", "high1440", "16851000"),
}
HEIGHT = 1080
FIELD_RATE = "60000/1001"


def layer(name, width, text, size, x, y, period, on):
    """透明な下地に動く文字を描き、フィールドの高さに縮める。period 秒のうち on 秒だけ表示する。"""
    return (
        f"color=c=black@0.0:s={width}x{HEIGHT}:r={FIELD_RATE},format=rgba,"
        f"drawtext=fontfile=font.ttf:text='{text}':fontsize={size}:fontcolor=white"
        f":borderw=3:bordercolor=black:x='{x}':y={y}"
        f":enable='lt(mod(t,{period}),{on})',"
        f"scale={width}:{HEIGHT // 2},setpts=N/({FIELD_RATE})/TB[{name}]"
    )


def filters(width, telop, logo):
    sar = "1" if width == 1920 else "4/3"
    chain = [
        f"[0:v]fps=24000/1001,scale={width}:{HEIGHT}:flags=lanczos,setsar={sar},"
        "format=yuv420p,telecine=first_field=top:pattern=23,setfield=tff,"
        f"separatefields,setpts=N/({FIELD_RATE})/TB[base]"
    ]
    last = "base"
    layers = []
    if telop:
        # n はフィールド番号。下部の除外領域 (高さの 85% から下) の中を左へ流す。
        layers.append(layer(
            "telop", width, "BREAKING NEWS  30i TELOP TEST  0123456789", 72,
            "w-mod(n*6\\,w+tw)", int(HEIGHT * 0.88), period=40, on=20,
        ))
    if logo:
        # 左上の除外領域 (544x246) の中を左右に動かす。
        layers.append(layer(
            "logo", width, "LOGO", 90, "40+mod(n*4\\,160)", 70, period=30, on=10,
        ))
    for name in (["telop"] if telop else []) + (["logo"] if logo else []):
        chain.append(f"[{last}][{name}]overlay=shortest=1:format=yuv420[with_{name}]")
        last = f"with_{name}"
    chain.append(f"[{last}]weave=first_field=top,setfield=tff,format=yuv420p,setsar={sar}[v]")
    return ";".join(layers + chain)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="24000/1001 fps の映像")
    parser.add_argument("output", type=Path, help="出力する .ts")
    parser.add_argument("--width", type=int, choices=sorted(PRESETS), default=1920)
    parser.add_argument("--font", type=Path, default=Path("C:/Windows/Fonts/arial.ttf"))
    parser.add_argument("--no-telop", dest="telop", action="store_false")
    parser.add_argument("--no-logo", dest="logo", action="store_false")
    args = parser.parse_args()

    bitrate, maxrate, level, muxrate = PRESETS[args.width]
    # フィルタの中で Windows のパスをエスケープしないように、フォントを作業フォルダへ写す。
    with tempfile.TemporaryDirectory() as work:
        shutil.copyfile(args.font, Path(work) / "font.ttf")
        command = [
            "ffmpeg", "-hide_banner", "-y", "-i", str(args.source.resolve()),
            "-filter_complex", filters(args.width, args.telop, args.logo),
            "-map", "[v]", "-map", "0:a:0?",
            "-c:v", "mpeg2video", "-profile:v", "main", "-level:v", level,
            "-b:v", bitrate, "-maxrate:v", maxrate, "-bufsize:v", "9781248",
            "-g", "15", "-bf", "2", "-flags", "+ilme+ildct", "-alternate_scan", "1",
            "-c:a", "aac", "-b:a", "256k", "-ar", "48000", "-ac", "2",
            "-muxdelay", "1.0", "-muxrate", muxrate,
            "-f", "mpegts", str(args.output.resolve()),
        ]
        subprocess.run(command, cwd=work, check=True)


if __name__ == "__main__":
    main()
