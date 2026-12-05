import argparse
import json
import shutil
import subprocess
import sys

WIDTH = 1440
HEIGHT = 1080
RATE_24 = '24000/1001'
RATE_30 = '30000/1001'
CYCLE_FIELDS = [(0, 0), (1, 1), (1, 2), (2, 3), (3, 3)]
SOURCES_PER_CYCLE = 4
MOUTH_COLOR = 'black'
BLUR_SIGMA = 2
NOISE_STRENGTH = 8
TEMPORAL_NOISE = 2

SEGMENTS = [
    dict(kind='32', frames=150, effect=None, box=(700, 500, 40, 24), runs=(3, 3)),
    dict(kind='32', frames=150, effect='hflip', box=(300, 700, 24, 16), runs=(3, 6, 3, 3, 9, 3, 3, 6)),
    dict(kind='32', frames=150, effect='vflip', box=(900, 300, 64, 40), runs=(6, 6, 3, 3, 3, 3, 12, 6)),
    dict(kind='22', frames=120, effect='negate', box=(700, 500, 40, 24), runs=(3, 3)),
    dict(kind='32', frames=150, effect=None, box=(500, 600, 40, 24), runs=(2, 2)),
    dict(kind='32', frames=150, effect='hflip', box=(1000, 800, 40, 24), runs=(3, 3, 3, 3, 3, 3, 3, 21)),
]


def validate():
    previous = None
    for i, s in enumerate(SEGMENTS):
        if len(s['runs']) % 2:
            sys.exit('区間 %d: runs は閉じ・開きの対で、偶数個にしてください' % i)
        if s['kind'] == '32' and s['frames'] % 5:
            sys.exit('区間 %d: 3:2 の区間の長さは 5 の倍数にしてください' % i)
        x, y, w, h = s['box']
        if x % 2 or y % 2 or w % 2 or h % 2:
            sys.exit('区間 %d: box は偶数の値にしてください' % i)
        if i and s['effect'] == previous:
            sys.exit('区間 %d: 前の区間と違う effect にしてください (SC にするため)' % i)
        previous = s['effect']


def is_open(runs, n):
    position = n % sum(runs)
    edge = 0
    for index, length in enumerate(runs):
        edge += length
        if position < edge:
            return index % 2 == 1
    return False


def open_ranges(runs):
    ranges = []
    edge = 0
    for index, length in enumerate(runs):
        if index % 2 == 1:
            ranges.append((edge, edge + length - 1))
        edge += length
    return ranges


def combed_frames(s):
    if s['kind'] == '22':
        return []
    result = []
    for k in range(s['frames']):
        cycle, phase = divmod(k, 5)
        top, bottom = (cycle * SOURCES_PER_CYCLE + f for f in CYCLE_FIELDS[phase])
        if is_open(s['runs'], top) != is_open(s['runs'], bottom):
            result.append(k)
    return result


def plan():
    rows = []
    start = 0
    for i, s in enumerate(SEGMENTS):
        rows.append(dict(
            segment=i, kind=s['kind'], start=start, frames=s['frames'], effect=s['effect'],
            box=list(s['box']), runs=list(s['runs']), combed=combed_frames(s),
        ))
        start += s['frames']
    return rows, start


def enable_expression(runs):
    period = sum(runs)
    terms = '+'.join('between(mod(n,%d),%d,%d)' % (period, a, b) for a, b in open_ranges(runs))
    return 'gt(%s,0)' % terms


def segment_graph(i, s):
    rate = RATE_24 if s['kind'] == '32' else RATE_30
    x, y, w, h = s['box']
    effect = s['effect'] or 'null'
    parts = [
        'testsrc2=s=%dx%d:r=%s:d=1,gblur=sigma=%d,noise=alls=%d:allf=u:all_seed=1,'
        'trim=end_frame=1,loop=loop=-1:size=1:start=0,%s,'
        "drawbox=x=%d:y=%d:w=%d:h=%d:color=%s:t=fill:enable='%s'" % (
            WIDTH, HEIGHT, rate, BLUR_SIGMA, NOISE_STRENGTH, effect, x, y, w, h, MOUTH_COLOR,
            enable_expression(s['runs'])),
    ]
    telecine = ',telecine=pattern=23' if s['kind'] == '32' else ''
    grain = ',noise=alls=%d:allf=t+u' % TEMPORAL_NOISE if TEMPORAL_NOISE else ''
    return '%s%s%s,trim=end_frame=%d,setpts=PTS-STARTPTS[v%d]' % (parts[0], telecine, grain, s['frames'], i)


def build(output):
    validate()
    rows, total = plan()
    graphs = [segment_graph(i, s) for i, s in enumerate(SEGMENTS)]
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
    parser = argparse.ArgumentParser(description='口パク相当 (小さな領域だけが動く) の試作映像と、正解の表を作る')
    parser.add_argument('output', help='出力ファイル (例: test_mouth_v3.m2ts)')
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
        json.dump(dict(total_frames=total, field_order='tff', width=WIDTH, height=HEIGHT, segments=rows), f, ensure_ascii=False, indent=2)
    print('作成: %s と %s' % (args.output, truth_path))
    if shutil.which('ffprobe'):
        out = subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'v:0', '-count_frames', '-show_entries', 'stream=nb_read_frames,field_order', '-of', 'default=nw=1', args.output], capture_output=True, text=True).stdout
        print(out.strip())


if __name__ == '__main__':
    main()
