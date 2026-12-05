import statistics
import sys

from analyze_still_scene import load, phase
from make_mouth_video import plan

THRESHOLD = 0.6
GOP = 15
PERCENTILE = 0.99


def correct_candidate(row, k):
    if row['kind'] == '32' and k % 5 in (2, 3):
        return 'p'
    return 'c'


def percentile(values, ratio):
    values = sorted(values)
    return values[int(len(values) * ratio)]


def report_segments(rows, segments):
    print('[結果1] 区間ごとの縞の出方と、位相が絞れるまで (しきい値 %.1f、SC のフレームは除く)' % THRESHOLD)
    for s in segments:
        start = s['start']
        combed = set(s['combed'])
        floor = []
        stripes = []
        for k in range(1, s['frames']):
            row = rows[start + k]
            floor.append(row['comb_%s_max' % correct_candidate(s, k)])
            if k in combed:
                stripes.append(row['comb_c_max'])
        events, best, consistent, lock, votes = phase(rows, start, start + s['frames'] - 1, {start}, THRESHOLD)
        print('区間 %d (%s、口 %dx%d): 床の中央値 %.3f、最大 %.3f、縞ありの comb_c_max %s、事象 %d 回、最良の位相 %d に一致 %d 回、絞れるまで %s、票 %s' % (
            s['segment'], '3:2' if s['kind'] == '32' else '2:2', s['box'][2], s['box'][3],
            statistics.median(floor), max(floor),
            '%.3f〜%.3f' % (min(stripes), max(stripes)) if stripes else '-',
            events, best, consistent, '+%d' % (lock - start) if lock is not None else 'なし', votes))


def report_totals(rows, segments):
    starts = {s['start'] for s in segments}
    low = []
    high = []
    sad_fs = []
    gap = []
    for frame, row in rows.items():
        if frame in starts:
            continue
        for key in ('comb_c_max', 'comb_p_max'):
            value = row[key]
            if value is not None:
                (low if value < THRESHOLD else high).append(value)
        if row['sad_fs'] is not None and row['sad_ss'] is not None:
            sad_fs.append(row['sad_fs'])
            gap.append(abs(row['sad_fs'] - row['sad_ss']))
    print('[結果2] 全体 (SC のフレームを除く)')
    print('comb_c_max と comb_p_max のうち %.1f 未満の値 (床): %d 個、中央値 %.3f、99%% 点 %.3f、最大 %.3f' % (
        THRESHOLD, len(low), statistics.median(low), percentile(low, PERCENTILE), max(low)))
    print('同じく %.1f 以上の値 (縞が出た値): %d 個、%.3f〜%.3f' % (THRESHOLD, len(high), min(high), max(high)))
    print('sad_fs の中央値 %.3f、|sad_fs - sad_ss| の中央値 %.4f' % (statistics.median(sad_fs), statistics.median(gap)))


def report_gop(rows, segments):
    max_block = {i: [] for i in range(GOP)}
    mean = {i: [] for i in range(GOP)}
    sad_frame = {i: [] for i in range(GOP)}
    for s in segments:
        for k in range(1, s['frames']):
            frame = s['start'] + k
            side = correct_candidate(s, k)
            max_block[frame % GOP].append(rows[frame]['comb_%s_max' % side])
            mean[frame % GOP].append(rows[frame]['comb_%s_mean' % side])
            sad_frame[frame % GOP].append(rows[frame]['sad_frame'])
    print('[結果3] frame %% %d ごとの、正しい候補側の値の中央値' % GOP)
    for i in range(GOP):
        print('%2d: max_block %.3f、mean %.4f、sad_frame %.3f' % (
            i, statistics.median(max_block[i]), statistics.median(mean[i]), statistics.median(sad_frame[i])))


def main():
    if len(sys.argv) != 2:
        sys.exit('使い方: python scripts/analyze_mouth_video.py docs/data/test_mouth_v3.csv')
    rows = load(sys.argv[1])
    segments, total = plan()
    print('[データ] %d フレーム (台本は %d フレーム)' % (len(rows), total))
    if len(rows) != total:
        sys.exit('フレーム数が台本と違います')
    report_segments(rows, segments)
    report_totals(rows, segments)
    report_gop(rows, segments)


if __name__ == '__main__':
    main()
