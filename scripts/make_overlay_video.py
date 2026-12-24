#!/usr/bin/env python3
"""24p の映像を 3:2 テレシネし、30i のテロップと 29.97p のロゴアニメーションを合成した MPEG-2 TS を作る。

テロップはテレシネ後のフィールド (59.94 fps) ごとに動かし、ロゴは連番の PNG (輝度は 29.97p) を
1 枚ずつ 2 フィールドに分けて重ねる。下の絵の 3:2 の並びは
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
FRAME_RATE = "30000/1001"
TELOP_PERIOD_FIELDS = 2400
TELOP_PIXELS_PER_FIELD = 6
LOGO_PERIOD_FRAMES = 900
LOGO_END_FRAMES = 300


def telop_layer(width):
    """右端から入って左端へ抜ける文字を透明な下地に描き、フィールドの高さに縮める。"""
    x = f"w-mod(n\\,{TELOP_PERIOD_FIELDS})*{TELOP_PIXELS_PER_FIELD}"
    return (
        f"color=c=black@0.0:s={width}x{HEIGHT}:r={FIELD_RATE},format=rgba,"
        "drawtext=fontfile=font.ttf:text='BREAKING NEWS  30i TELOP TEST  0123456789'"
        f":fontsize=72:fontcolor=white:borderw=3:bordercolor=black:x='{x}':y={int(HEIGHT * 0.88)},"
        f"scale={width}:{HEIGHT // 2},settb=1001/60000,setpts=N[telop]"
    )


def logo_layer(name, first_input, x, width):
    """背景との差を不透明度にして、ロゴを左から x px に置き、フレームを 2 フィールドに分ける。"""
    return (
        f"[{first_input}:v]format=gbrp,split[{name}_color][{name}_diff];"
        f"[{first_input + 1}:v]format=gbrp[{name}_back];"
        f"[{name}_diff][{name}_back]blend=all_mode=difference,"
        f"extractplanes=g+b+r[{name}_g][{name}_b][{name}_r];"
        f"[{name}_g][{name}_b]blend=all_mode=lighten[{name}_gb];"
        f"[{name}_gb][{name}_r]blend=all_mode=lighten,"
        f"lut=c0='clip((val-8)*255/32,0,255)'[{name}_alpha];"
        f"[{name}_color][{name}_alpha]alphamerge,format=rgba,"
        f"pad=1920:{HEIGHT}:{x}:0:color=black@0.0,scale={width}:{HEIGHT},"
        f"setfield=tff,separatefields,settb=1001/60000,setpts=N[{name}]"
    )


def filters(width, telop, logos):
    sar = "1" if width == 1920 else "4/3"
    chain = [
        f"[0:v]fps=24000/1001,scale={width}:{HEIGHT}:flags=lanczos,setsar={sar},"
        "format=yuv420p,telecine=first_field=top:pattern=23,setfield=tff,"
        f"separatefields,settb=1001/60000,setpts=N[base]"
    ]
    last = "base"
    layers = []
    names = []
    if telop:
        layers.append(telop_layer(width))
        names.append("telop")
    for index, (name, x) in enumerate(logos):
        layers.append(logo_layer(name, 1 + index * 2, x, width))
        names.append(name)
    for name in names:
        chain.append(f"[{last}][{name}]overlay=shortest=1:format=yuv420[with_{name}]")
        last = f"with_{name}"
    chain.append(f"[{last}]weave=first_field=top,setfield=tff,format=yuv420p,setsar={sar}[v]")
    return ";".join(layers + chain)


def logo_inputs(name, background, shown, start, work):
    """1 周期分の連番を作る。表示しない区間は背景にする (差がないので透明になる)。"""
    sequence = [background] * start + shown
    sequence += [background] * (LOGO_PERIOD_FRAMES - len(sequence))
    for index, path in enumerate(sequence):
        shutil.copyfile(path, Path(work) / f"{name}_{index:04d}.png")
    shutil.copyfile(background, Path(work) / f"{name}_back.png")
    return [
        "-framerate", FRAME_RATE, "-loop", "1", "-i", f"{name}_%04d.png",
        "-i", f"{name}_back.png",
    ]


def logo_frames(parser, folder):
    frames = sorted(path.resolve() for path in folder.glob("*.png"))
    if len(frames) < 2:
        parser.error(f"{folder} に PNG が 2 枚以上必要である")
    return frames


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="24000/1001 fps の映像")
    parser.add_argument("output", type=Path, help="出力する .ts")
    parser.add_argument("--width", type=int, choices=sorted(PRESETS), default=1920)
    parser.add_argument("--font", type=Path, default=Path("C:/Windows/Fonts/arial.ttf"))
    parser.add_argument("--no-telop", dest="telop", action="store_false")
    parser.add_argument("--logo-in", type=Path, help="出現の連番 PNG のフォルダ。1 枚目は背景だけの画像")
    parser.add_argument("--logo-out", type=Path, help="消去の連番 PNG のフォルダ。最後の画像は背景だけ")
    parser.add_argument("--logo-in-x", type=int, default=100, help="出現の画像の左端の位置")
    parser.add_argument("--logo-out-x", type=int, default=0, help="消去の画像の左端の位置")
    args = parser.parse_args()

    if bool(args.logo_in) != bool(args.logo_out):
        parser.error("--logo-in と --logo-out は両方指定する")

    bitrate, maxrate, level, muxrate = PRESETS[args.width]
    # フィルタの中で Windows のパスをエスケープしないように、フォントを作業フォルダへ写す。
    with tempfile.TemporaryDirectory() as work:
        shutil.copyfile(args.font, Path(work) / "font.ttf")
        overlays = []
        logos = []
        if args.logo_in:
            in_back, *appear = logo_frames(parser, args.logo_in)
            *disappear, out_back = logo_frames(parser, args.logo_out)
            out_start = LOGO_END_FRAMES - len(disappear)
            hold = out_start - len(appear)
            if hold < 0:
                parser.error(f"ロゴの画像は、背景を除いて合計 {LOGO_END_FRAMES} 枚以内にする")
            appear += [appear[-1]] * hold
            overlays += logo_inputs("logo_in", in_back, appear, 0, work)
            overlays += logo_inputs("logo_out", out_back, disappear, out_start, work)
            logos = [("logo_in", args.logo_in_x), ("logo_out", args.logo_out_x)]
        command = [
            "ffmpeg", "-hide_banner", "-y", "-i", str(args.source.resolve()), *overlays,
            "-filter_complex", filters(args.width, args.telop, logos),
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
