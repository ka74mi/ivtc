import argparse
import json
import os
import subprocess
import sys

from make_mouth_video import CYCLE_FIELDS, SOURCES_PER_CYCLE, is_open

THRESHOLD = 5.0
MARGIN = 16
OUTSIDE = (100, 100)
ZOOM = 6


def mouth_rect(box):
    x, y, w, h = box
    return x - MARGIN, y - MARGIN, w + 2 * MARGIN, h + 2 * MARGIN


def decode(video, ffmpeg, start, frames, rect):
    x, y, w, h = rect
    graph = 'trim=start_frame=%d:end_frame=%d,crop=%d:%d:%d:%d,format=gray' % (start, start + frames, w, h, x, y)
    command = [ffmpeg, '-v', 'error', '-i', video, '-vf', graph, '-fps_mode', 'passthrough', '-f', 'rawvideo', '-']
    data = subprocess.run(command, check=True, capture_output=True).stdout
    size = w * h
    return [data[i:i + size] for i in range(0, len(data), size)]


def comb_score(frame, w, h):
    rows = [frame[r * w:(r + 1) * w] for r in range(h)]
    adjacent = sum(abs(a - b) for r in range(h - 1) for a, b in zip(rows[r], rows[r + 1])) / ((h - 1) * w)
    same = sum(abs(a - b) for r in range(h - 2) for a, b in zip(rows[r], rows[r + 2])) / ((h - 2) * w)
    return adjacent - same


def scores(video, ffmpeg, row, rect):
    frames = decode(video, ffmpeg, row['start'], row['frames'], rect)
    return [comb_score(f, rect[2], rect[3]) for f in frames]


def verdict(ok):
    return 'OK' if ok else 'NG'


def report_segment(video, ffmpeg, row):
    rect = mouth_rect(row['box'])
    outside = (OUTSIDE[0], OUTSIDE[1], rect[2], rect[3])
    inside = scores(video, ffmpeg, row, rect)
    away = scores(video, ffmpeg, row, outside)
    expected = set(row['combed'])
    detected = {k for k, v in enumerate(inside) if v > THRESHOLD}
    wrong = sorted(expected ^ detected)
    comb_values = [inside[k] for k in expected]
    clean_values = [v for k, v in enumerate(inside) if k not in expected]
    ok_inside = not wrong and len(inside) == row['frames']
    ok_outside = len(away) == row['frames'] and max(away) <= THRESHOLD
    print('区間 %d (%s、%d フレーム、口 %dx%d): 縞の期待 %d 枚、検出 %d 枚、不一致 %d 枚 %s' % (
        row['segment'], '3:2' if row['kind'] == '32' else '2:2', row['frames'], row['box'][2], row['box'][3],
        len(expected), len(detected), len(wrong), verdict(ok_inside)))
    print('    口の縞量: 縞ありの最小 %s、縞なしの最大 %.2f' % (
        '%.2f' % min(comb_values) if comb_values else '-', max(clean_values)))
    print('    口の外の縞量: 最大 %.2f %s' % (max(away), verdict(ok_outside)))
    return ok_inside and ok_outside


def sample_frames(row):
    combed = row['combed']
    clean_open = None
    for k in range(row['frames']):
        if row['kind'] == '32':
            cycle, phase = divmod(k, 5)
            fields = [cycle * SOURCES_PER_CYCLE + f for f in CYCLE_FIELDS[phase]]
        else:
            fields = [k, k]
        if k not in combed and all(is_open(row['runs'], n) for n in fields):
            clean_open = k
            break
    return combed[0] if combed else None, clean_open


def write_png(video, ffmpeg, row, local, name, png_dir):
    x, y, w, h = mouth_rect(row['box'])
    frame = row['start'] + local
    graph = 'select=eq(n\\,%d),crop=%d:%d:%d:%d,scale=iw*%d:ih*%d:flags=neighbor' % (frame, w, h, x, y, ZOOM, ZOOM)
    path = os.path.join(png_dir, 'segment%d_%s_frame%d.png' % (row['segment'], name, frame))
    subprocess.run([ffmpeg, '-v', 'error', '-y', '-i', video, '-vf', graph, '-frames:v', '1', path], check=True)
    return path


def main():
    parser = argparse.ArgumentParser(description='口パク映像の縞が、正解表どおり口の位置だけに出ているかを確かめる')
    parser.add_argument('video')
    parser.add_argument('truth')
    parser.add_argument('--ffmpeg', default='ffmpeg')
    parser.add_argument('--png-dir', help='縞のあるフレームとないフレームの口の周りを拡大して保存する')
    args = parser.parse_args()

    with open(args.truth, encoding='utf-8') as f:
        truth = json.load(f)
    print('[結果] 縞量 = 隣の行との差の平均 - 1 行おいた行との差の平均 (しきい値 %.1f)。口の周りは箱の四方に %d 画素足した範囲、口の外は (%d, %d) からの同じ大きさの範囲' % (
        THRESHOLD, MARGIN, OUTSIDE[0], OUTSIDE[1]))
    results = [report_segment(args.video, args.ffmpeg, row) for row in truth['segments']]
    if args.png_dir:
        os.makedirs(args.png_dir, exist_ok=True)
        for row in truth['segments']:
            combed, clean = sample_frames(row)
            for local, name in ((combed, 'comb'), (clean, 'clean')):
                if local is not None:
                    print('保存: %s' % write_png(args.video, args.ffmpeg, row, local, name, args.png_dir))
    if not all(results):
        sys.exit(1)


if __name__ == '__main__':
    main()
