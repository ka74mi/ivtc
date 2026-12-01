import csv, io, os, statistics as st, sys

THRESHOLD = 0.6
LOW_THRESHOLD = 0.4
MARGINS = (0.05, 0.1)

CONFIG = {
    'out.csv': {
        'exclude': {54, 141, 142, 215, 409},
        'segments': [('0-53', 0, 53, None), ('54-140', 54, 140, 54), ('142-214', 142, 214, 142),
                     ('215-408', 215, 408, 215), ('409-541', 409, 541, 409), ('542-593', 542, 593, 542)],
    },
    'A.csv': {
        'exclude': {138, 139, 363, 364, 461, 553, 554},
        'segments': [('0-137', 0, 137, None), ('139-362', 139, 362, 139), ('364-460', 364, 460, 364),
                     ('461-478', 461, 478, 461), ('479-552', 479, 552, None), ('554-597', 554, 597, 554)],
    },
    'honpen-to-cm.csv': {
        'exclude': {233, 234, 324},
        'segments': [('0-232', 0, 232, None), ('234-323', 234, 323, 234), ('324-597', 324, 597, 324)],
    },
    'cm-to-honpen.csv': {
        'exclude': {160, 312},
        'segments': [('0-159', 0, 159, None), ('160-311', 160, 311, 160), ('312-591', 312, 591, 312)],
    },
}


def load(path):
    lines = open(path, encoding='utf-8').read().splitlines()
    start = next(i for i, l in enumerate(lines) if l.startswith('frame,'))
    rows = {}
    for r in csv.DictReader(io.StringIO('\n'.join(lines[start:]))):
        rows[int(r['frame'])] = {k: (float(v) if v != '' else None) for k, v in r.items() if k != 'frame'}
    return rows


def val(rows, f, key):
    return rows.get(f, {}).get(key)


def candidate_phases(kind, f):
    q = f % 5
    if kind == 'c':
        return {(q - 3) % 5, (q - 4) % 5}
    return {(q - 1) % 5, (q - 2) % 5}


def events(rows, a, b, exclude, t):
    result = []
    for f in range(a, min(b, max(rows)) + 1):
        if f in exclude:
            continue
        c, p = val(rows, f, 'comb_c_max'), val(rows, f, 'comb_p_max')
        if c is None or p is None:
            continue
        if c > t and p > t:
            continue
        if c > t:
            result.append((f, 'c'))
        elif p > t:
            result.append((f, 'p'))
    return result


def phase(rows, a, b, exclude, t):
    ev = events(rows, a, b, exclude, t)
    votes = [0] * 5
    for f, k in ev:
        for r in candidate_phases(k, f):
            votes[r] += 1
    if not ev:
        return 0, None, 0, None, votes
    best = votes.index(max(votes))
    consistent = sum(best in candidate_phases(k, f) for f, k in ev)
    possible = set(range(5))
    lock = None
    for f, k in ev:
        narrowed = possible & candidate_phases(k, f)
        possible = narrowed if narrowed else candidate_phases(k, f)
        if len(possible) == 1 and lock is None:
            lock = f
    return len(ev), best, consistent, lock, votes


def span(rows, a, b, key):
    return [rows[f][key] for f in range(a, b + 1) if f in rows and rows[f][key] is not None]


def median_abs_diff(rows, a, b):
    return st.median(abs(rows[f]['sad_fs'] - rows[f]['sad_ss']) for f in range(a, b + 1) if f in rows)


def residue_medians(rows, a, b):
    out = {}
    for res in range(5):
        out[res] = (st.median(rows[f]['sad_fs'] for f in range(a, b + 1) if f % 5 == res),
                    st.median(rows[f]['sad_ss'] for f in range(a, b + 1) if f % 5 == res))
    return out


def flagged(rows, a, b, t):
    return [(f, round(rows[f]['comb_c_max'], 3), round(rows[f]['comb_p_max'], 3), round(rows[f]['comb_n_max'], 3))
            for f in range(a, b + 1) if f in rows and any((rows[f][k] or 0) >= t for k in ('comb_c_max', 'comb_p_max', 'comb_n_max'))]


def classify(rows, a, b, margin):
    result = {}
    for f in range(a, b + 1):
        c, p = val(rows, f, 'comb_c_mean'), val(rows, f, 'comb_p_mean')
        if c is None or p is None:
            continue
        d = (p - c) / (p + c + 1e-9)
        result[f] = 'ox' if d > margin else ('xo' if d < -margin else 'oo')
    return result


def longest_run(flags):
    best = current = 0
    for flag in flags:
        current = current + 1 if flag else 0
        best = max(best, current)
    return best


def longest_gap(frames):
    gaps = [y - x for x, y in zip(frames, frames[1:])]
    return max(gaps) if gaps else None


def abs_runs(rows, a, b, t):
    ox, xo = [], []
    for f in range(a, b + 1):
        c, p = val(rows, f, 'comb_c_max'), val(rows, f, 'comb_p_max')
        if c is None or p is None:
            ox.append(False)
            xo.append(False)
            continue
        ox.append(c < t and p >= t)
        xo.append(c >= t and p < t)
    return longest_run(ox), longest_run(xo)


def detrended(values):
    n = len(values)
    return [values[i] - st.fmean(values[max(0, i - 4):min(n, i + 5)]) for i in range(n)]


def lag_correlation(values, lag):
    x = detrended(values)
    return st.correlation(x[:-lag], x[lag:])


def excess_slope(rows, a, b):
    frames = [f for f in range(a, b + 1) if f in rows and None not in (rows[f]['comb_p_mean'], rows[f]['comb_n_mean'], rows[f]['comb_c_mean'])]
    x = [rows[f]['sad_fs'] for f in frames]
    y = [rows[f]['comb_p_mean'] - rows[f]['comb_c_mean'] for f in frames]
    return st.linear_regression(x, y).slope, st.correlation(x, y)


def smallest_candidate(rows, a, b):
    counts = {'comb_c_mean': 0, 'comb_p_mean': 0, 'comb_n_mean': 0}
    total = 0
    for f in range(a, b + 1):
        vs = {k: val(rows, f, k) for k in counts}
        if None in vs.values():
            continue
        counts[min(vs, key=vs.get)] += 1
        total += 1
    return counts, total


def report_phase(name, rows, config):
    print('[結果1,3] 位相と位相が定まる位置 (縞のイベントのしきい値 %.1f / %.1f)' % (THRESHOLD, LOW_THRESHOLD))
    for label, a, b, sc in config['segments']:
        for t in (THRESHOLD, LOW_THRESHOLD):
            n, best, consistent, lock, votes = phase(rows, a, b, config['exclude'], t)
            offset = '' if lock is None or sc is None else ' (SC+%d)' % (lock - sc)
            print('  %s %s T=%.1f events=%d r=%s consistent=%d/%d lock=%s%s votes=%s' % (name, label, t, n, best, consistent, n, lock, offset, votes))


def report_out(rows):
    print('[結果2,3] out.csv の静止・口パク区間')
    for a, b in ((0, 53), (55, 140)):
        print('  %d-%d: SC 先頭を除き c/p/n の max が %.1f 以上のフレーム (frame, c, p, n)=%s sad_frame 中央値=%.3f' % (a, b, THRESHOLD, flagged(rows, a, b, THRESHOLD), st.median(span(rows, a, b, 'sad_frame'))))
    for a, b in ((164, 202), (237, 407), (409, 541)):
        print('  %d-%d: sad_fs と sad_ss の差の中央値=%.4f sad_fs の中央値=%.3f sad_ss の中央値=%.3f' % (a, b, median_abs_diff(rows, a, b), st.median(span(rows, a, b, 'sad_fs')), st.median(span(rows, a, b, 'sad_ss'))))
    base = [v for k in ('comb_c_max', 'comb_p_max') for v in span(rows, 142, 408, k) if v < THRESHOLD]
    high = [v for k in ('comb_c_max', 'comb_p_max') for v in span(rows, 142, 408, k) if v >= THRESHOLD]
    ordered = sorted(base)
    print('  142-408: 0.6 未満の c/p の max は 中央値=%.3f 99%%点=%.3f、0.6 以上は %d 個で 最小=%.3f 最大=%.3f' % (st.median(base), ordered[int(0.99 * (len(ordered) - 1))], len(high), min(high), max(high)))
    print('  混合フレーム 141: 余り=%d c の max=%.3f' % (141 % 5, rows[141]['comb_c_max']))


def report_a(rows):
    print('[結果1,2,3] A.csv の静止・白転・SC 先頭')
    for a, b in ((140, 362), (480, 552)):
        print('  %d-%d: c/p/n の max が %.1f 以上のフレーム (frame, c, p, n)=%s sad_frame 中央値=%.3f sad_fs と sad_ss の差の中央値=%.4f' % (a, b, THRESHOLD, flagged(rows, a, b, THRESHOLD), st.median(span(rows, a, b, 'sad_frame')), median_abs_diff(rows, a, b)))
    print('  SC 先頭 139: 余り=%d p の max=%.3f 候補の位相=%s' % (139 % 5, rows[139]['comb_p_max'], sorted(candidate_phases('p', 139))))
    for f in (138, 363, 553):
        print('  混合フレーム %d: 余り=%d c の max=%.3f' % (f, f % 5, rows[f]['comb_c_max']))
    for f in range(478, 483):
        print('  frame %d: c の max=%.3f p の max=%.3f sad_frame=%.3f mean_luma=%.3f' % (f, rows[f]['comb_c_max'], rows[f]['comb_p_max'], rows[f]['sad_frame'], rows[f]['mean_luma']))
    print('  白転 461-478 で r=0 と一致しないイベント:', [(f, k, round(rows[f]['comb_%s_max' % k], 3), f % 5) for f, k in events(rows, 462, 478, set(), THRESHOLD) if 0 not in candidate_phases(k, f)])
    print('  364-460 (r=0) の余りごとの sad_fs, sad_ss の中央値:', {r: tuple(round(x, 3) for x in v) for r, v in residue_medians(rows, 366, 460).items()})


def report_honpen_to_cm(rows):
    print('[結果3,5] honpen-to-cm.csv')
    print('  本編 238-323 (r=0) の余りごとの sad_fs, sad_ss の中央値:', {r: tuple(round(x, 3) for x in v) for r, v in residue_medians(rows, 238, 323).items()})
    a, b = 325, 597
    n = b - a + 1
    print('  CM %d-%d (%d フレーム): max が %.1f 以上の数 c=%d p=%d n=%d、sad_fs と sad_ss の差の中央値=%.4f' % (a, b, n, THRESHOLD,
          sum(v >= THRESHOLD for v in span(rows, a, b, 'comb_c_max')), sum(v >= THRESHOLD for v in span(rows, a, b, 'comb_p_max')),
          sum(v >= THRESHOLD for v in span(rows, a, b, 'comb_n_max')), median_abs_diff(rows, a, b)))
    slope, corr = excess_slope(rows, 326, 596)
    print('  CM 326-596: (p の mean - c の mean) と sad_fs の傾き=%.4f 相関=%.2f' % (slope, corr))
    print('  c の max の中央値=%.3f' % st.median(span(rows, a, b, 'comb_c_max')))


def report_cm_to_honpen(rows):
    print('[結果3,4,5] cm-to-honpen.csv')
    print('  本編 317-591 (r=4) の余りごとの sad_fs, sad_ss の中央値:', {r: tuple(round(x, 3) for x in v) for r, v in residue_medians(rows, 317, 591).items()})
    a, b = 1, 158
    print('  静止 %d-%d: comb の mean の中央値 c/p/n=%s max の中央値 c/p/n=%s sad_co=%.2f sad_fs=%.2f' % (a, b,
          [round(st.median(span(rows, a, b, k)), 3) for k in ('comb_c_mean', 'comb_p_mean', 'comb_n_mean')],
          [round(st.median(span(rows, a, b, k)), 3) for k in ('comb_c_max', 'comb_p_max', 'comb_n_max')],
          st.median(span(rows, a, b, 'sad_co')), st.median(span(rows, a, b, 'sad_fs'))))
    a, b = 161, 311
    print('  CM %d-%d (%d フレーム): max が %.1f 以上の数 c=%d p=%d n=%d、max の中央値 c/p/n=%s' % (a, b, b - a + 1, THRESHOLD,
          sum(v >= THRESHOLD for v in span(rows, a, b, 'comb_c_max')), sum(v >= THRESHOLD for v in span(rows, a, b, 'comb_p_max')),
          sum(v >= THRESHOLD for v in span(rows, a, b, 'comb_n_max')),
          [round(st.median(span(rows, a, b, k)), 3) for k in ('comb_c_max', 'comb_p_max', 'comb_n_max')]))
    counts, total = smallest_candidate(rows, 162, 310)
    print('  CM 162-310: mean が最小の候補の数 %s (計 %d)' % (counts, total))
    slope, corr = excess_slope(rows, 162, 310)
    print('  CM 162-310: (p の mean - c の mean) と sad_fs の傾き=%.4f 相関=%.2f' % (slope, corr))
    lags = [lag_correlation(span(rows, 165, 308, k), 5) for k in ('comb_c_mean', 'comb_p_mean', 'comb_n_mean', 'sad_fs', 'sad_ss', 'sad_po', 'sad_co')]
    print('  CM 165-308: ラグ 5 の自己相関 最小=%.2f 最大=%.2f' % (min(lags), max(lags)))
    print('  sad_co と sad_fs の中央値の比 (CM 161-311)=%.2f' % (st.median(span(rows, 161, 311, 'sad_co')) / st.median(span(rows, 161, 311, 'sad_fs'))))


def report_relative(files):
    print('[結果5] c と p の相対比較で数えた xo (余白ごと)')
    targets = (('honpen-to-cm.csv', '本編 235-323', 235, 323), ('cm-to-honpen.csv', '本編 313-591', 313, 591),
               ('honpen-to-cm.csv', 'CM 325-597', 325, 597), ('cm-to-honpen.csv', 'CM 162-311', 162, 311))
    for margin in MARGINS:
        for fname, label, a, b in targets:
            cl = classify(files[fname], a, b, margin)
            xo = [f for f in sorted(cl) if cl[f] == 'xo']
            ox_run = longest_run(cl[f] == 'ox' for f in sorted(cl))
            print('  余白=%.2f %s %s: xo=%d xo の最大の間隔=%s ox の最長の連続=%d' % (margin, fname, label, len(xo), longest_gap(xo), ox_run))
    for fname, label, a, b in targets:
        print('  絶対値 %.1f の最長の連続 (ox, xo) %s %s: %s' % (THRESHOLD, fname, label, abs_runs(files[fname], a, b, THRESHOLD)))


def main(paths):
    files = {os.path.basename(p): load(p) for p in paths}
    for name, config in CONFIG.items():
        if name in files:
            report_phase(name, files[name], config)
    if 'out.csv' in files:
        report_out(files['out.csv'])
    if 'A.csv' in files:
        report_a(files['A.csv'])
    if 'honpen-to-cm.csv' in files:
        report_honpen_to_cm(files['honpen-to-cm.csv'])
    if 'cm-to-honpen.csv' in files:
        report_cm_to_honpen(files['cm-to-honpen.csv'])
    if 'honpen-to-cm.csv' in files and 'cm-to-honpen.csv' in files:
        report_relative(files)


if __name__ == '__main__':
    main(sys.argv[1:])
