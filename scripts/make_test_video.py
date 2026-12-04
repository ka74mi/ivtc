import argparse
import json
import math
import shutil
import subprocess
import sys

WIDTH = 1440
HEIGHT = 1080
BAR_WIDTH = 48
BAR_SPEED = 480
RATE_24 = '24000/1001'
RATE_30 = '30000/1001'
FPS_30 = 30000 / 1001

SEGMENTS = [
    dict(kind='32', frames=301, sc=None, effect=None),
    dict(kind='32', frames=150, sc=False, effect=None),
    dict(kind='32', frames=150, sc=True, effect='hflip'),
    dict(kind='22', frames=120, sc=True, effect='vflip'),
    dict(kind='32', frames=151, sc=False, effect='vflip'),
    dict(kind='32', frames=100, sc=True, effect='negate'),
    dict(kind='32', frames=100, sc=False, effect='negate'),
    dict(kind='22', frames=90, sc=False, effect='negate'),
    dict(kind='32', frames=100, sc=True, effect=None, still=1.0, freeze=True),
    dict(kind='22', frames=120, sc=False, effect=None),
]


def validate():
    previous = None
    for i, s in enumerate(SEGMENTS):
        if i == 0:
            if s['sc'] is not None:
                sys.exit('先頭の区間の sc は None にしてください')
        elif s['sc'] == (s['effect'] == previous):
            sys.exit('区間 %d: sc=True なら前の区間と違う effect、sc=False なら同じ effect にしてください' % i)
        previous = s['effect']


def plan():
    rows = []
    start = 0
    previous = None
    for i, s in enumerate(SEGMENTS):
        row = dict(segment=i, kind=s['kind'], start=start, frames=s['frames'], sc=bool(s['sc']), effect=s['effect'], still=s.get('still', 0.0), freeze=s.get('freeze', False))
        if s['kind'] == '32':
            row['phase0_residue'] = start % 5
            row['sad_fs_low_residue'] = (start + 2) % 5
            row['phase_shift'] = None
            if previous is not None and previous['kind'] == '32':
                row['phase_shift'] = previous['frames'] % 5 != 0
        rows.append(row)
        previous = row
        start += s['frames']
    return rows, start


def segment_graph(i, s, start):
    rate = RATE_24 if s['kind'] == '32' else RATE_30
    fps = 24000 / 1001 if s['kind'] == '32' else FPS_30
    needed = math.ceil(s['frames'] * (0.8 if s['kind'] == '32' else 1.0))
    duration = needed / fps + 1
    still = s.get('still', 0.0)
    t0 = start / FPS_30 if s['sc'] is False else 0.0
    span = WIDTH - BAR_WIDTH
    x = "%d*abs(mod((max(t-%.6f,0)+%.6f)*%d/%d,2)-1)" % (span, still, t0, BAR_SPEED, span)
    base = 'testsrc2=s=%dx%d:r=%s:d=%.6f' % (WIDTH, HEIGHT, rate, duration)
    if s.get('freeze'):
        base += ',trim=end_frame=1,loop=loop=-1:size=1:start=0'
    effect = s['effect'] or 'null'
    parts = [
        '%s,%s[bg%d]' % (base, effect, i),
        'color=c=white:s=%dx%d:r=%s:d=%.6f[bar%d]' % (BAR_WIDTH, HEIGHT, rate, duration, i),
        "[bg%d][bar%d]overlay=x='%s':y=0:shortest=1[pic%d]" % (i, i, x, i),
    ]
    telecine = 'telecine=pattern=23,' if s['kind'] == '32' else ''
    parts.append('[pic%d]%strim=end_frame=%d,setpts=PTS-STARTPTS[v%d]' % (i, telecine, s['frames'], i))
    return ';\n'.join(parts)


def build(output):
    validate()
    rows, total = plan()
    graphs = [segment_graph(i, s, rows[i]['start']) for i, s in enumerate(SEGMENTS)]
    inputs = ''.join('[v%d]' % i for i in range(len(SEGMENTS)))
    graphs.append('%sconcat=n=%d:v=1:a=0,fps=30000/1001,format=yuv420p,setfield=tff[outv]' % (inputs, len(SEGMENTS)))
    command = [
        'ffmpeg', '-hide_banner', '-loglevel', 'error', '-y',
        '-filter_complex', ';\n'.join(graphs),
        '-map', '[outv]', '-an',
        '-c:v', 'mpeg2video', '-profile:v', 'main', '-pix_fmt', 'yuv420p',
        '-flags', '+ilme+ildct',
        '-b:v', '12M', '-minrate', '12M', '-maxrate', '12M', '-bufsize', '2M',
        '-g', '15', '-aspect', '16:9',
        '-color_primaries', 'bt709', '-color_trc', 'bt709',
        '-f', 'mpegts', output,
    ]
    return command, rows, total


def main():
    parser = argparse.ArgumentParser(description='3:2 と 2:2 を混在させた試作映像と、正解の表を作る')
    parser.add_argument('output', help='出力ファイル (例: test_mixed_v2.m2ts)')
    parser.add_argument('--ffmpeg', default='ffmpeg')
    parser.add_argument('--dry-run', action='store_true', help='ffmpeg を実行せず、コマンドを表示する')
    args = parser.parse_args()

    command, rows, total = build(args.output)
    command[0] = args.ffmpeg
    truth_path = args.output.rsplit('.', 1)[0] + '.truth.json'
    if args.dry_run:
        print(' '.join('"%s"' % c if ' ' in c or ';' in c else c for c in command))
        return
    if shutil.which(args.ffmpeg) is None:
        sys.exit('ffmpeg が見つかりません (--ffmpeg でパスを指定できます)')
    print('総フレーム数 (予定): %d' % total)
    subprocess.run(command, check=True)
    with open(truth_path, 'w', encoding='utf-8') as f:
        json.dump(dict(total_frames=total, field_order='tff', segments=rows), f, ensure_ascii=False, indent=2)
    print('作成: %s と %s' % (args.output, truth_path))
    if shutil.which('ffprobe'):
        out = subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'v:0', '-count_frames', '-show_entries', 'stream=nb_read_frames,field_order', '-of', 'default=nw=1', args.output], capture_output=True, text=True).stdout
        print(out.strip())


if __name__ == '__main__':
    main()
