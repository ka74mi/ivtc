import collections
import statistics
import sys

from analyze_still_scene import LOW_THRESHOLD, MARGINS, THRESHOLD, classify, load, longest_gap, phase, smallest_candidate, val

EXCLUDE = {150, 151, 301, 751, 1200, 2099, 2549, 2996, 3448, 3899, 4046, 4047}
MIXED = (150, 4046)
SCENE_CHANGES = (151, 301, 751, 1200, 2099, 2549, 2996, 3448, 3899, 4047)
CM_BLOCK = (301, 3898)
SEGMENTS = [
    ('本編 0-149', 0, 149, None),
    ('本編 151-300', 151, 300, 151),
    ('CM7 (3:2) 3448-3898', 3448, 3898, 3448),
    ('本編 3899-4045', 3899, 4045, 3899),
    ('本編 4047-4184', 4047, 4184, 4047),
]
CMS = [
    ('CM1 (2:2)', 301, 750),
    ('CM2 (2:2)', 751, 1199),
    ('CM4 (2:2)', 2099, 2548),
    ('CM5 (2:2)', 2549, 2995),
    ('CM6 (2:2)', 2996, 3447),
    ('CM7 (3:2)', 3448, 3898),
]


def report_data(rows):
    frames = sorted(rows)
    contiguous = frames == list(range(frames[0], frames[-1] + 1))
    print('[データ] 行数=%d 最初の frame=%d 最後の frame=%d 連続=%s' % (len(frames), frames[0], frames[-1], contiguous))


def report_boundaries(rows):
    print('[データ] メモの SC と混合フレームの sad_frame (前の frame、その frame、次の frame)')
    for f in sorted(SCENE_CHANGES + MIXED):
        kind = '混合' if f in MIXED else 'SC'
        print('  %s %d: %.3f %.3f %.3f' % (kind, f, rows[f - 1]['sad_frame'], rows[f]['sad_frame'], rows[f + 1]['sad_frame']))


def report_phase(rows):
    print('[結果1] 位相と位相が定まる位置 (縞のイベントのしきい値 %.1f / %.1f)' % (THRESHOLD, LOW_THRESHOLD))
    for label, a, b, sc in SEGMENTS:
        for t in (THRESHOLD, LOW_THRESHOLD):
            n, best, consistent, lock, votes = phase(rows, a, b, EXCLUDE, t)
            offset = '' if lock is None or sc is None else ' (SC+%d)' % (lock - sc)
            print('  %s T=%.1f events=%d r=%s consistent=%d/%d lock=%s%s votes=%s' % (label, t, n, best, consistent, n, lock, offset, votes))


def report_duplicates(rows):
    print('[結果1] 重複の証拠 (余りごとの中央値。sad_fs が低い余りの予測は (r+3)%5、sad_ss は r)')
    for label, a, b, _ in SEGMENTS:
        r = phase(rows, a, b, EXCLUDE, THRESHOLD)[1]
        fs = residue_medians_of(rows, a, b, 'sad_fs')
        ss = residue_medians_of(rows, a, b, 'sad_ss')
        print('  %s r=%d 予測: sad_fs 余り %d、sad_ss 余り %d' % (label, r, (r + 3) % 5, r))
        print('    sad_fs (余り 0-4): %s 最小の余り=%d' % (format_values(fs), fs.index(min(fs))))
        print('    sad_ss (余り 0-4): %s 最小の余り=%d' % (format_values(ss), ss.index(min(ss))))


def report_pattern(rows):
    print('[結果2] 余りごとの c と p の縞 (しきい値 %.1f、o は縞なし、x は縞あり)' % THRESHOLD)
    for label, a, b, _ in SEGMENTS:
        table = {r: collections.Counter() for r in range(5)}
        for f in range(a, b + 1):
            c, p = val(rows, f, 'comb_c_max'), val(rows, f, 'comb_p_max')
            if f in EXCLUDE or c is None or p is None:
                continue
            table[f % 5][('x' if c > THRESHOLD else 'o') + ('x' if p > THRESHOLD else 'o')] += 1
        print('  %s' % label)
        for r in range(5):
            print('    余り %d: %s' % (r, ' '.join('%s=%d' % (k, table[r][k]) for k in ('oo', 'ox', 'xo', 'xx'))))
    for f in MIXED:
        print('  混合フレーム %d: 余り=%d c の max=%.3f p の max=%.3f' % (f, f % 5, rows[f]['comb_c_max'], rows[f]['comb_p_max']))


def comb_p_counts(rows, a, b):
    parts = []
    for r in range(5):
        frames = [f for f in range(a, b + 1) if f % 5 == r and val(rows, f, 'comb_p_max') is not None]
        parts.append('%d/%d' % (sum(rows[f]['comb_p_max'] > THRESHOLD for f in frames), len(frames)))
    return ' '.join(parts)


def residue_medians_of(rows, a, b, key):
    values = [[] for _ in range(5)]
    for f in range(a, b + 1):
        if f not in EXCLUDE and rows[f][key] is not None:
            values[f % 5].append(rows[f][key])
    return [statistics.median(v) for v in values]


def format_values(values):
    return ' '.join('%.3f' % v for v in values)


def report_cm(rows):
    print('[結果3] CM ごとの c と p')
    for label, a, b in CMS:
        counts, total = smallest_candidate(rows, a + 1, b)
        n, best, consistent, lock, votes = phase(rows, a + 1, b, EXCLUDE, THRESHOLD)
        top = max(votes) if n else 0
        print('  %s %d-%d (%d フレーム): mean が最小 c=%d p=%d n=%d / %d、位相の票=%s (最多 %d/%d)' % (
            label, a, b, b - a + 1, counts['comb_c_mean'], counts['comb_p_mean'], counts['comb_n_mean'], total, votes, top, n))
        print('    p の max が %.1f を超えた数 (余り 0-4): %s' % (THRESHOLD, comb_p_counts(rows, a + 1, b)))
        print('    sad_frame の中央値 (余り 0-4): %s' % format_values(residue_medians_of(rows, a + 1, b, 'sad_frame')))
        for margin in MARGINS:
            cl = classify(rows, a + 1, b, margin)
            kinds = collections.Counter(cl.values())
            xo = [f for f in sorted(cl) if cl[f] == 'xo']
            print('    余白=%.2f oo=%d ox=%d xo=%d xo の最大の間隔=%s' % (margin, kinds['oo'], kinds['ox'], len(xo), longest_gap(xo)))


def report_carryover(rows):
    first, last = CM_BLOCK
    length = last - first + 1
    before = phase(rows, 151, 300, EXCLUDE, THRESHOLD)[1]
    after = phase(rows, 4047, 4184, EXCLUDE, THRESHOLD)[1]
    print('[結果4] CM 枠の長さと位相')
    print('  CM 枠 %d-%d: %d フレーム、5 で割った余り %d' % (first, last, length, length % 5))
    print('  前の位相 r=%d、後の位相 r=%d、位相差 (後 - 前、mod 5)=%d' % (before, after, (after - before) % 5))


def main(path):
    rows = load(path)
    report_data(rows)
    report_boundaries(rows)
    report_phase(rows)
    report_duplicates(rows)
    report_pattern(rows)
    report_cm(rows)
    report_carryover(rows)


if __name__ == '__main__':
    main(sys.argv[1])
