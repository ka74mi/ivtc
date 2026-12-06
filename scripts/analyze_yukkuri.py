import statistics
import sys

from analyze_still_scene import load, phase

THRESHOLDS = (0.6, 0.4)
GOP = 15
PERCENTILE = 0.99
MOTION_START = 217
STILL_RANGES = ((36, 215), (416, 477), (607, 638), (655, 743))
SEGMENTS = (
    ('6-35 少しだけ動き', 6, 35, {6}),
    ('36-215 静止', 36, 215, set()),
    ('216-415 スクロール', 216, 415, set()),
    ('416-477 静止', 416, 477, set()),
    ('478-604 背景は停止、キャラクターが動く', 478, 604, {478}),
    ('606-638 静止', 606, 638, {606}),
    ('639-644 瞬き', 639, 644, set()),
    ('655-743 静止', 655, 743, set()),
)
ONSET = range(214, 226)


def median(values):
    return statistics.median(values) if values else float('nan')


def percentile(values, ratio):
    values = sorted(values)
    return values[int(len(values) * ratio)]


def report_segments(rows):
    print('[結果1] メモの区間ごとの値 (中央値)')
    for name, a, b, _ in SEGMENTS:
        frames = [rows[f] for f in range(a, b + 1)]
        print('%s: sad_frame %.3f、comb_c_max %.3f (最大 %.3f)、comb_p_max の最大 %.3f' % (
            name,
            median([r['sad_frame'] for r in frames]),
            median([r['comb_c_max'] for r in frames]),
            max(r['comb_c_max'] for r in frames),
            max((r['comb_p_max'] or 0) for r in frames)))


def report_phase(rows):
    print('[結果2] 位相 (最良の位相、事象の数、位相が絞れたフレーム)。事象は comb_c_max と comb_p_max の片方だけがしきい値を超えたフレーム')
    for name, a, b, exclude in SEGMENTS:
        for t in THRESHOLDS:
            events, best, consistent, lock, votes = phase(rows, a, b, exclude, t)
            print('%s、しきい値 %.1f: 事象 %d 回、最良の位相 %s に一致 %d 回、絞れたフレーム %s、票 %s' % (
                name, t, events, best, consistent, lock if lock is not None else 'なし', votes))
    a = 216
    for t in THRESHOLDS:
        _, _, _, lock, _ = phase(rows, a, 415, set(), t)
        print('スクロールの動き出し (frame %d) から位相が絞れるまで、しきい値 %.1f: %s' % (
            MOTION_START, t, '%d フレーム (frame %d)' % (lock - MOTION_START, lock) if lock is not None else 'なし'))


def report_onset(rows):
    print('[結果3] 動き出しの前後の値 (q = frame % 5)')
    for f in ONSET:
        r = rows[f]
        print('frame %d (q=%d): sad_frame %.3f、comb_c_max %.3f、comb_p_max %.3f' % (
            f, f % 5, r['sad_frame'], r['comb_c_max'], r['comb_p_max']))
    scroll = [rows[f] for f in range(216, 416)]
    events = sum((r['comb_c_max'] > THRESHOLDS[0]) != (r['comb_p_max'] > THRESHOLDS[0]) for r in scroll)
    print('スクロール 200 フレームのうち、事象が出たフレーム: %d' % events)
    print('スクロールの速さ (sad_frame の中央値、20 フレームごと): %s' % ', '.join(
        '%.2f' % median([rows[f]['sad_frame'] for f in range(a, a + 20)]) for a in range(216, 416, 20)))


def report_floor(rows):
    frames = [f for a, b in STILL_RANGES for f in range(a, b + 1)]
    values = [rows[f][k] for f in frames for k in ('comb_c_max', 'comb_p_max') if rows[f][k] is not None]
    print('[結果4] 静止区間の床 (36-215、416-477、607-638、655-743。SC の frame 606 は除く)')
    print('comb_c_max と comb_p_max: %d 個、中央値 %.3f、99%% 点 %.3f、最大 %.3f、sad_fs の中央値 %.3f' % (
        len(values), median(values), percentile(values, PERCENTILE), max(values),
        median([rows[f]['sad_fs'] for f in frames])))


def explained(rows, key, frames, period):
    values = [rows[f][key] for f in frames]
    mean = statistics.mean(values)
    total = sum((v - mean) ** 2 for v in values)
    groups = {}
    for f in frames:
        groups.setdefault(f % period, []).append(rows[f][key])
    within = sum(sum((v - statistics.mean(g)) ** 2 for v in g) for g in groups.values())
    return 1 - within / total


def report_gop(rows):
    frames = [f for a, b in STILL_RANGES for f in range(a, b + 1)]
    print('[結果5] 静止区間の GOP')
    still = list(range(36, 216))
    for key in ('comb_c_mean', 'comb_c_max', 'sad_frame'):
        ranked = sorted(((explained(rows, key, still, p), p) for p in range(2, 31)), reverse=True)[:3]
        print('36-215 の %s を frame %% P で分けたときの、分散の説明率の上位: %s' % (
            key, '、'.join('P=%d で %.3f' % (p, r) for r, p in ranked)))
    print('frame %% %d ごとの中央値 (静止区間の全体)' % GOP)
    for i in range(GOP):
        group = [f for f in frames if f % GOP == i]
        print('%2d: max_block %.3f、mean %.4f、sad_frame %.3f (n=%d)' % (
            i, median([rows[f]['comb_c_max'] for f in group]),
            median([rows[f]['comb_c_mean'] for f in group]),
            median([rows[f]['sad_frame'] for f in group]), len(group)))


def main():
    if len(sys.argv) != 2:
        sys.exit('使い方: python scripts/analyze_yukkuri.py docs/data/yukkuri.csv')
    rows = load(sys.argv[1])
    print('[データ] %d フレーム' % len(rows))
    report_segments(rows)
    report_phase(rows)
    report_onset(rows)
    report_floor(rows)
    report_gop(rows)


if __name__ == '__main__':
    main()
