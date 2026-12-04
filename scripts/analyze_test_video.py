import collections
import statistics
import sys

from analyze_still_scene import load
from make_test_video import FPS_30, plan

LOW_RATIO = 0.35
WINDOW = 7
SCENE_CHANGE_RATIO = 10
STILL_LIMIT = 0.5
MOTION_MARGIN = 5


def describe(rows, i):
    return '2:2' if rows[i]['kind'] == '22' else '3:2'


def local_median(data, f, a, b):
    values = [data[g]['sad_fs'] for g in range(max(a, f - WINDOW), min(b, f + WINDOW + 1)) if g != f]
    return statistics.median(values)


def motion_start(row):
    return row['start'] + round(row['still'] * FPS_30)


def report_data(data, total):
    frames = sorted(data)
    contiguous = frames == list(range(frames[0], frames[-1] + 1))
    print('[データ] 行数=%d (期待 %d) 最初の frame=%d 最後の frame=%d 連続=%s' % (len(frames), total, frames[0], frames[-1], contiguous))


def report_duplicates(data, rows):
    print('[結果1] sad_fs が小さいフレームの余り (しきい値は前後 %d フレームの窓の中央値の %.2f 倍)。静止区間は動き出しの %d フレーム後から数える' % (WINDOW, LOW_RATIO, MOTION_MARGIN))
    for row in rows:
        a = row['start']
        b = a + row['frames']
        begin = max(a, 1) if not row['still'] else motion_start(row) + MOTION_MARGIN
        frames = range(begin, b)
        low = [f for f in frames if data[f]['sad_fs'] < LOW_RATIO * local_median(data, f, begin, b)]
        counts = dict(sorted(collections.Counter(f % 5 for f in low).items()))
        if row['kind'] == '22':
            expected_text, ok = '小さいフレームなし', not low
        else:
            expected = row['sad_fs_low_residue']
            count = sum(1 for f in frames if f % 5 == expected)
            expected_text = '余り %d の %d フレーム' % (expected, count)
            ok = set(counts) == {expected} and len(low) == count
        print('  区間 %d (%s) frame %d-%d 小さいフレーム=%d 余りごとの数=%s 予測=%s %s' % (row['segment'], describe(rows, row['segment']), begin, b - 1, len(low), counts, expected_text, 'OK' if ok else 'NG'))


def report_boundaries(data, rows):
    median = statistics.median(r['sad_frame'] for r in data.values() if r['sad_frame'] is not None)
    print('[結果2] 区間の先頭の sad_frame。全体の中央値=%.2f、その %d 倍を超えたら SC とみなす' % (median, SCENE_CHANGE_RATIO))
    for previous, row in zip(rows, rows[1:]):
        f = row['start']
        ratio = data[f]['sad_frame'] / median
        sc = ratio > SCENE_CHANGE_RATIO
        shift = '' if row['kind'] == '22' or previous['kind'] == '22' else (' 位相ずれ=%s' % ('あり' if row['phase_shift'] else 'なし'))
        print('  %d: %s→%s%s SC=%s sad_frame=%.1f (%.1f 倍) 予測 SC=%s %s' % (f, describe(rows, previous['segment']), describe(rows, row['segment']), shift, 'あり' if sc else 'なし', data[f]['sad_frame'], ratio, 'あり' if row['sc'] else 'なし', 'OK' if sc == row['sc'] else 'NG'))


def report_still(data, rows):
    print('[結果3] 静止区間 (SC の次から sad_frame が %.1f 未満で連続するフレーム数)' % STILL_LIMIT)
    for row in rows:
        if not row['still']:
            continue
        a = row['start']
        run = 0
        while data[a + 1 + run]['sad_frame'] < STILL_LIMIT:
            run += 1
        expected = motion_start(row) - a - 1
        end = a + run
        comb = max(data[f]['comb_c_mean'] for f in range(a + 1, end + 1))
        print('  区間 %d: 静止=%d フレーム (frame %d-%d) 予測=%d (±1 まで許容) 静止中の comb_c_mean の最大=%.3f %s' % (row['segment'], run, a + 1, end, expected, comb, 'OK' if abs(run - expected) <= 1 else 'NG'))


def report_comb(data, rows):
    print('[結果4] 3:2 の区間の縞量 comb_c_mean の中央値 (I フレーム = 位相 2 と 3、P フレーム = それ以外)')
    for row in rows:
        if row['kind'] != '32':
            continue
        a = row['start']
        b = a + row['frames']
        begin = max(a, 1) if not row['still'] else motion_start(row) + MOTION_MARGIN
        i_residues = {(a + 2) % 5, (a + 3) % 5}
        i_values = [data[f]['comb_c_mean'] for f in range(begin, b) if f % 5 in i_residues]
        p_values = [data[f]['comb_c_mean'] for f in range(begin, b) if f % 5 not in i_residues]
        i, p = statistics.median(i_values), statistics.median(p_values)
        print('  区間 %d: I=%.3f P=%.3f (I/P=%.1f 倍)' % (row['segment'], i, p, i / p))


def main(path):
    rows, total = plan()
    data = load(path)
    report_data(data, total)
    report_duplicates(data, rows)
    report_boundaries(data, rows)
    report_still(data, rows)
    report_comb(data, rows)


if __name__ == '__main__':
    main(sys.argv[1])
