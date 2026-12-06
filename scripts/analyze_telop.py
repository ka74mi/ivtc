import statistics
import sys

from analyze_still_scene import candidate_phases, load, phase

THRESHOLD = 0.6
DIFF_THRESHOLDS = (0.005, 0.01, 0.02, 0.03, 0.05)
DIFF_EVENT_THRESHOLDS = (0.01, 0.02)
TELOP_START = 188
TELOP_END = 787
SCENE_CUTS = {8, 158, 330, 398, 488, 577, 817}
SEGMENTS = (
    ('8-157 アイキャッチ', 9, 157),
    ('158-187 スクロール (テロップ前)', 159, 187),
    ('188-329 スクロール (テロップ中)', 189, 329),
    ('330-397 下スクロールと大きな動き', 331, 397),
    ('398-487 大きな動き', 399, 487),
    ('488-576 スクロールと大きな動き', 489, 576),
    ('577-583 静止', 578, 583),
    ('584-611 大きな動き', 584, 611),
    ('612-641 静止', 612, 641),
    ('642-787 ズームインと上スクロール (テロップ中)', 643, 787),
    ('788-816 (テロップ後)', 788, 816),
    ('817-896 右スクロール', 818, 896),
)
SCENES = (
    ('8-157 アイキャッチ', 8, 157),
    ('158-187 (テロップ前)', 158, 187),
    ('188-329', 188, 329),
    ('330-397', 330, 397),
    ('398-487', 398, 487),
    ('488-576', 488, 576),
    ('577-786 (静止からズーム)', 577, 786),
    ('788-816 (テロップ後)', 788, 816),
    ('817-896', 817, 896),
)
WINDOW_SCENES = (
    ('158-187 (テロップ前)', 159, 187),
    ('188-329 スクロール', 189, 329),
    ('398-487 大きな動き', 399, 487),
    ('488-576', 489, 576),
    ('817-896 (テロップ後)', 818, 896),
)


def median(values):
    return statistics.median(values)


def percentile(values, ratio):
    values = sorted(values)
    return values[int(len(values) * ratio)]


def classify(rows, frame):
    c = rows[frame]['comb_c_max'] > THRESHOLD
    p = (rows[frame]['comb_p_max'] or 0) > THRESHOLD
    if c and p:
        return 'both'
    if c:
        return 'c'
    if p:
        return 'p'
    return 'none'


def diff(rows, frame):
    return rows[frame]['comb_c_mean'] - rows[frame]['comb_p_mean']


def lock_of(events):
    votes = [0] * 5
    for frame, kind in events:
        for r in candidate_phases(kind, frame):
            votes[r] += 1
    if not events:
        return 0, None, 0, None
    best = votes.index(max(votes))
    consistent = sum(best in candidate_phases(k, f) for f, k in events)
    possible = set(range(5))
    lock = None
    for frame, kind in events:
        narrowed = possible & candidate_phases(kind, frame)
        possible = narrowed if narrowed else candidate_phases(kind, frame)
        if len(possible) == 1 and lock is None:
            lock = frame
    return len(events), best, consistent, lock


def diff_events(rows, start, end, exclude, threshold):
    events = []
    for frame in range(start, end + 1):
        if frame in exclude or rows[frame]['comb_p_mean'] is None:
            continue
        d = diff(rows, frame)
        if d > threshold:
            events.append((frame, 'c'))
        elif d < -threshold:
            events.append((frame, 'p'))
    return events


def describe(result, start):
    events, best, consistent, lock = result
    return '%d 回、位相 %s に一致 %d 回、絞れるまで %s' % (
        events, best, consistent, '+%d' % (lock - start) if lock is not None else 'なし')


def report_segments(telop, crop):
    print('[結果1] 区間ごとの中央値 (comb_c_max、comb_p_max、comb_c_mean、sad_frame)。テロップありと対照')
    for name, a, b in SEGMENTS:
        cells = []
        for rows in (telop, crop):
            cells.append('%.3f、%.3f、%.4f、%.2f' % tuple(
                median([rows[f][k] for f in range(a, b + 1)])
                for k in ('comb_c_max', 'comb_p_max', 'comb_c_mean', 'sad_frame')))
        print('%s: あり %s / 対照 %s' % (name, cells[0], cells[1]))


def report_events(telop, crop):
    print('[結果2] comb_c_max と comb_p_max による事象 (しきい値 %.1f) と位相。両方が高いフレームは事象にならない' % THRESHOLD)
    for name, a, b in SCENES:
        exclude = {a} & SCENE_CUTS
        cells = []
        for rows in (telop, crop):
            ev, best, consistent, lock, _ = phase(rows, a, b, exclude, THRESHOLD)
            cells.append((ev, best, consistent, lock))
        both = [sum(1 for f in range(a, b + 1) if f not in exclude and classify(rows, f) == 'both')
                for rows in (telop, crop)]
        print('%s: あり %s / 対照 %s / 両方が高いフレーム あり %d、対照 %d' % (
            name, describe(cells[0], a), describe(cells[1], a), both[0], both[1]))


def report_offset(telop, crop):
    frames = [f for f in range(TELOP_START + 1, TELOP_END + 1) if f not in SCENE_CUTS]
    print('[結果3] テロップの寄与 (あり - 対照、frame %d-%d、SC を除く)' % (TELOP_START + 1, TELOP_END))
    for key in ('comb_c_mean', 'comb_p_mean'):
        values = [telop[f][key] - crop[f][key] for f in frames]
        print('%s: 中央値 %.4f、5%% 点 %.4f、95%% 点 %.4f' % (
            key, median(values), percentile(values, 0.05), percentile(values, 0.95)))
    groups = {}
    for f in frames:
        groups.setdefault(classify(crop, f), []).append(f)
    print('対照の分類 (max_block が %.1f を超えるか): %s' % (
        THRESHOLD, '、'.join('%s %d' % (k, len(v)) for k, v in sorted(groups.items()))))
    print('comb_c_mean - comb_p_mean の中央値と 5-95% 点 (対照の分類ごと)')
    for kind in ('c', 'p', 'none', 'both'):
        cells = []
        for rows in (telop, crop):
            values = [diff(rows, f) for f in groups[kind]]
            cells.append('%+.4f (%+.4f〜%+.4f)' % (median(values), percentile(values, 0.05), percentile(values, 0.95)))
        print('%s: あり %s / 対照 %s' % (kind, cells[0], cells[1]))
    print('差のしきい値ごとの、対照の分類 (both を除く) との一致 (テロップありの CSV)')
    for th in DIFF_THRESHOLDS:
        total = 0
        agree = 0
        for kind in ('c', 'p', 'none'):
            for f in groups[kind]:
                d = diff(telop, f)
                got = 'c' if d > th else 'p' if d < -th else 'none'
                total += 1
                agree += got == kind
        print('しきい値 %.3f: %d / %d (%.1f%%)' % (th, agree, total, 100 * agree / total))


def report_diff_events(telop, crop):
    print('[結果4] comb_c_mean - comb_p_mean による事象と位相')
    for th in DIFF_EVENT_THRESHOLDS:
        print('差のしきい値 %.2f' % th)
        for name, a, b in SCENES:
            exclude = {a} & SCENE_CUTS
            cells = [lock_of(diff_events(rows, a, b, exclude, th)) for rows in (telop, crop)]
            print('%s: あり %s / 対照 %s' % (name, describe(cells[0], a), describe(cells[1], a)))


def report_sad(telop, crop):
    print('[結果5] 5 フレームの窓 (frame % 5 == 0 から) で sad_fs が最小になる位置 q の分布')
    for name, a, b in WINDOW_SCENES:
        for label, rows in (('あり', telop), ('対照', crop)):
            histogram = [0] * 5
            windows = 0
            for start in range(a - a % 5 + 5, b - 4, 5):
                values = [rows[start + i]['sad_fs'] for i in range(5)]
                if None in values:
                    continue
                histogram[values.index(min(values))] += 1
                windows += 1
            print('%s、%s: %d 窓、分布 %s' % (name, label, windows, histogram))
    print('静止 (612-641) の sad_fs、sad_ss、|sad_fs - sad_ss| の中央値')
    for label, rows in (('あり', telop), ('対照', crop)):
        print('%s: %.3f、%.3f、%.4f' % (
            label,
            median([rows[f]['sad_fs'] for f in range(612, 642)]),
            median([rows[f]['sad_ss'] for f in range(612, 642)]),
            median([abs(rows[f]['sad_fs'] - rows[f]['sad_ss']) for f in range(612, 642)])))


def main():
    if len(sys.argv) != 3:
        sys.exit('使い方: python scripts/analyze_telop.py docs/data/telop.csv docs/data/telop_crop.csv')
    telop = load(sys.argv[1])
    crop = load(sys.argv[2])
    print('[データ] テロップあり %d フレーム、対照 %d フレーム' % (len(telop), len(crop)))
    if len(telop) != len(crop):
        sys.exit('フレーム数が違います')
    report_segments(telop, crop)
    report_events(telop, crop)
    report_offset(telop, crop)
    report_diff_events(telop, crop)
    report_sad(telop, crop)


if __name__ == '__main__':
    main()
