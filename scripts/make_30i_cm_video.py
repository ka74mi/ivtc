#!/usr/bin/env python3
"""3:2 の本編、フル 30i の CM、3:2 の本編をつないだ MPEG-2 TS を作る。"""

import argparse
import subprocess
from pathlib import Path

from make_overlay_video import FIELD_RATE, HEIGHT, PRESETS

SOURCE_FRAMES = 288
CM_FRAMES = 450
INTERLEAVE = {"tff": "interleave_top", "bff": "interleave_bottom"}
CM = {
    "pan": (
        f"testsrc2=s=2400x{HEIGHT}:r={FIELD_RATE},trim=end_frame=1,"
        f"loop=loop=-1:size=1,settb=1001/60000,setpts=N,crop=1920:{HEIGHT}:mod(n*2\\,480):0"
    ),
    "part": (
        f"smptehdbars=s=1920x{HEIGHT}:r={FIELD_RATE}[back];"
        f"testsrc2=s=480x360:r={FIELD_RATE}[box];"
        "[back][box]overlay=x='200+mod(n*2\\,1200)':y=360"
    ),
}


def filters(width, cm, order):
    sar = "1" if width == 1920 else "4/3"
    frame = f"scale={width}:{HEIGHT},setsar={sar},format=yuv420p"
    film = (
        f"fps=24000/1001,trim=end_frame={SOURCE_FRAMES},{frame},"
        "telecine=first_field=top:pattern=23,settb=1001/30000,setpts=N"
    )
    return ";".join([
        "[0:v]split[a][b]",
        f"[a]{film}[head]",
        f"[b]{film}[tail]",
        f"{CM[cm]},{frame},trim=end_frame={CM_FRAMES * 2},"
        f"tinterlace=mode={INTERLEAVE[order]},settb=1001/30000,setpts=N[cm]",
        f"[head][cm][tail]concat=n=3,setfield=tff,setsar={sar}[v]",
    ])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="24000/1001 fps で 288 フレーム以上の映像")
    parser.add_argument("output", type=Path, help="出力する .ts")
    parser.add_argument("--width", type=int, choices=sorted(PRESETS), default=1920)
    parser.add_argument("--cm", choices=sorted(CM), default="pan", help="CM の動き")
    parser.add_argument(
        "--cm-field-order", choices=sorted(INTERLEAVE), default="tff",
        help="CM のフィールド順。ストリームは TFF のままにする",
    )
    args = parser.parse_args()

    bitrate, maxrate, level, muxrate = PRESETS[args.width]
    subprocess.run([
        "ffmpeg", "-hide_banner", "-y", "-i", str(args.source),
        "-filter_complex", filters(args.width, args.cm, args.cm_field_order), "-map", "[v]",
        "-c:v", "mpeg2video", "-profile:v", "main", "-level:v", level,
        "-b:v", bitrate, "-maxrate:v", maxrate, "-bufsize:v", "9781248",
        "-g", "15", "-bf", "2", "-flags", "+ilme+ildct", "-alternate_scan", "1",
        "-muxdelay", "1.0", "-muxrate", muxrate, "-f", "mpegts", str(args.output),
    ], check=True)


if __name__ == "__main__":
    main()
