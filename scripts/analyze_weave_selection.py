import statistics
import sys
from pathlib import Path

from analyze_still_scene import load

DATA = Path(__file__).resolve().parent.parent / 'docs' / 'data'
VISIBLE = 0.6


def phase_truth(start, f):
    return 'p' if (f - start) % 5 in (2, 3) else 'c'


def residue_truth(r, f):
    return 'p' if f % 5 in ((r + 3) % 5, (r + 4) % 5) else 'c'


def label_truth(label):
    return 'p' if label == 'I' else 'c'


def op_ed_labels(text):
    labels = []
    i = 0
    while i < len(text):
        if text[i] == '(':
            i = text.index(')', i) + 1
            continue
        labels.append(text[i])
        i += 1
    return labels


def build_datasets():
    datasets = {}

    rows = load(str(DATA / 'mixed-cadence-v2.csv'))
    seg = [(0, 301, '32'), (301, 150, '32'), (451, 150, '32'), (601, 120, '22'), (721, 151, '32'),
           (872, 100, '32'), (972, 100, '32'), (1072, 90, '22'), (1162, 100, '32'), (1262, 120, '22')]
    truth = {}
    for start, n, kind in seg:
        for f in range(start, start + n):
            truth[f] = 'c' if kind == '22' else phase_truth(start, f)
    datasets['v2 (台本)'] = (rows, truth, {f for f in range(1162, 1192)})

    rows = load(str(DATA / 'mixed-cadence.csv'))
    seg = [(0, 300, '32'), (300, 91, '32'), (391, 120, '22'), (511, 301, '32'), (812, 90, '32'), (902, 120, '22')]
    truth = {}
    for start, n, kind in seg:
        for f in range(start, start + n):
            truth[f] = 'c' if kind == '22' else phase_truth(start, f)
    datasets['v1 (台本)'] = (rows, truth, set())

    rows = load(str(DATA / 'test_mouth_v3.csv'))
    seg = [(0, 150, '32'), (150, 150, '32'), (300, 150, '32'), (450, 120, '22'), (570, 150, '32'), (720, 150, '32')]
    truth = {}
    for start, n, kind in seg:
        for f in range(start, start + n):
            truth[f] = 'c' if kind == '22' else phase_truth(start, f)
    datasets['v3 口パク (台本)'] = (rows, truth, set())

    rows = load(str(DATA / 'yukkuri.csv'))
    truth = {f: ('p' if f % 5 in (4, 0) else 'c') for f in range(36, 416)}
    datasets['yukkuri 静止 (実動画)'] = (rows, {f: t for f, t in truth.items() if f <= 216}, set())
    datasets['yukkuri スクロール (実動画)'] = (rows, {f: t for f, t in truth.items() if f >= 217}, set())

    rows = load(str(DATA / 'cm-break.csv'))
    exclude = {150, 151, 301, 751, 1200, 2099, 2549, 2996, 3448, 3899, 4046, 4047}
    parts = [
        ('cm-break 本編 3:2 (実動画)', [(0, 149, 2), (151, 300, 2), (3899, 4045, 3), (4047, 4184, 3)]),
        ('cm-break CM7 3:2 (実動画)', [(3448, 3898, 1)]),
    ]
    for name, spans in parts:
        truth = {}
        for a, b, r in spans:
            for f in range(a, b + 1):
                truth[f] = residue_truth(r, f)
        datasets[name] = (rows, truth, exclude)
    truth = {}
    for a, b in [(301, 750), (751, 1199), (2099, 2548), (2549, 2995), (2996, 3447)]:
        for f in range(a, b + 1):
            truth[f] = 'c'
    datasets['cm-break CM 2:2 (実動画)'] = (rows, truth, exclude)

    for name, labels_line in (('OP', 'OP.csv'), ('ED', 'ED.csv')):
        lines = (DATA / labels_line).read_text(encoding='utf-8').splitlines()
        labels = op_ed_labels(lines[2])
        rows = load(str(DATA / labels_line))
        truth = {i: label_truth(l) for i, l in enumerate(labels)}
        datasets['%s 目視ラベル (実動画)' % name] = (rows, truth, set())

    return datasets


def d_of(rows, f, key):
    r = rows.get(f)
    if r is None:
        return None
    c, p = r['comb_c_' + key], r['comb_p_' + key]
    if c is None or p is None:
        return None
    s = c + p
    return 0.0 if s == 0 else (c - p) / s


def choose_mean(m):
    return lambda rows, f: 'p' if (d_of(rows, f, 'mean') or 0.0) > m else 'c'


def choose_max(m):
    return lambda rows, f: 'p' if (d_of(rows, f, 'max') or 0.0) > m else 'c'


def choose_relative(a, b):
    def pick(rows, f):
        dm = d_of(rows, f, 'max')
        if dm is None:
            return 'c'
        if dm > a:
            return 'p'
        if dm < -a:
            return 'c'
        return 'p' if (d_of(rows, f, 'mean') or 0.0) > b else 'c'
    return pick


def choose_abs(t, fallback=None):
    def pick(rows, f):
        r = rows[f]
        c, p = r['comb_c_max'], r['comb_p_max']
        if c is None or p is None:
            return 'c'
        if c > t and p <= t:
            return 'p'
        if c <= t:
            return 'c'
        if fallback is None:
            return 'c'
        return 'p' if (d_of(rows, f, 'mean') or 0.0) > fallback else 'c'
    return pick


def score(rows, truth, exclude, chooser):
    frames = wrong = visible = c_for_p = p_for_c = 0
    for f, t in truth.items():
        if f in exclude or f not in rows:
            continue
        r = rows[f]
        if r['comb_c_max'] is None or r['comb_p_max'] is None:
            continue
        frames += 1
        pick = chooser(rows, f)
        if pick == t:
            continue
        if max(r['comb_c_max'], r['comb_p_max']) < VISIBLE:
            continue
        wrong += 1
        if r['comb_%s_max' % pick] >= VISIBLE:
            visible += 1
        if t == 'p':
            c_for_p += 1
        else:
            p_for_c += 1
    return frames, wrong, visible, c_for_p, p_for_c


def percentile(values, q):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * q))]


def report_separation(datasets):
    print('[結果1] 正解ごとの d = (c - p) / (c + p) の分布。p が正解のフレームでは d が大きく、c が正解では小さいはず')
    for key in ('mean', 'max'):
        print('  --- %s' % key)
        for name, (rows, truth, exclude) in datasets.items():
            for t in ('p', 'c'):
                ds = [d_of(rows, f, key) for f, tr in truth.items()
                      if tr == t and f not in exclude and f in rows and max(rows[f]['comb_c_max'] or 0, rows[f]['comb_p_max'] or 0) >= VISIBLE]
                ds = [d for d in ds if d is not None]
                if not ds:
                    continue
                print('  %-30s 正解=%s n=%4d 最小=%+.3f 5%%=%+.3f 中央値=%+.3f 95%%=%+.3f 最大=%+.3f' % (
                    name, t, len(ds), min(ds), percentile(ds, 0.05), statistics.median(ds), percentile(ds, 0.95), max(ds)))


def report_rules(datasets):
    rules = [('絶対 0.6 (c のみ超えたら p)', choose_abs(0.6)),
             ('絶対 1.0 (c のみ超えたら p)', choose_abs(1.0)),
             ('絶対 0.6 + mean 余白 0.05', choose_abs(0.6, 0.05)),
             ('絶対 1.0 + mean 余白 0.05', choose_abs(1.0, 0.05))]
    for m in (0.0, 0.05, 0.1, 0.2, 0.3, 0.5, 0.7):
        rules.append(('mean 余白 %.2f' % m, choose_mean(m)))
    for m in (0.0, 0.05, 0.1, 0.2, 0.3, 0.5, 0.7):
        rules.append(('max 余白 %.2f' % m, choose_max(m)))
    for a in (0.05, 0.1, 0.15, 0.2, 0.3):
        for b in (0.05, 0.1, 0.15):
            rules.append(('相対 max %.2f → mean %.2f' % (a, b), choose_relative(a, b)))
    print('[結果2] 規則ごとの、正解と違う選択で縞が影響する枚数 (wrong) と、選んだ側に縞が見える枚数 (visible)。書式は wrong/visible (c を選ぶべき所で p、p を選ぶべき所で c)')
    names = list(datasets)
    print('  %-30s ' % '規則' + ' '.join('%-12s' % n[:10] for n in names))
    for rname, chooser in rules:
        cells = []
        total_wrong = total_visible = 0
        for name in names:
            rows, truth, exclude = datasets[name]
            frames, wrong, visible, cp, pc = score(rows, truth, exclude, chooser)
            total_wrong += wrong
            total_visible += visible
            cells.append('%3d/%-3d' % (wrong, visible))
        print('  %-30s ' % rname + ' '.join('%-12s' % c for c in cells) + '  合計 wrong=%d visible=%d' % (total_wrong, total_visible))
    print('  (列の順: %s)' % ' / '.join(names))


def report_flips(datasets):
    print('[結果3] 縞が出ていないフレーム (c と p の max がどちらも 0.6 未満) での選択のばらつき: p を選んだ割合と、c と p の切り替わり回数')
    for rname, chooser in (('mean 余白 0.00', choose_mean(0.0)), ('mean 余白 0.05', choose_mean(0.05)), ('mean 余白 0.10', choose_mean(0.1)), ('mean 余白 0.20', choose_mean(0.2)), ('相対 max 0.15 → mean 0.10', choose_relative(0.15, 0.1))):
        print('  --- %s' % rname)
        for name, (rows, truth, exclude) in datasets.items():
            frames = sorted(f for f in truth if f in rows and f not in exclude and rows[f]['comb_c_max'] is not None and rows[f]['comb_p_max'] is not None
                            and max(rows[f]['comb_c_max'], rows[f]['comb_p_max']) < VISIBLE)
            if not frames:
                continue
            picks = [chooser(rows, f) for f in frames]
            flips = sum(1 for a, b, fa, fb in zip(picks, picks[1:], frames, frames[1:]) if fb == fa + 1 and a != b)
            print('  %-30s n=%4d p を選んだ割合=%.2f 切り替わり=%d' % (name, len(frames), picks.count('p') / len(picks), flips))


def report_fallback(datasets, a=0.15):
    print('[結果4] 縞が影響するフレーム (c と p のどちらかの max が %.1f 以上) のうち、max の差が同程度 (|d_max| <= %.2f) で mean に回った枚数と、そのうち p が正解の枚数' % (VISIBLE, a))
    for name, (rows, truth, exclude) in datasets.items():
        by_max = by_mean = mean_p = 0
        for f, t in truth.items():
            if f in exclude or f not in rows:
                continue
            r = rows[f]
            if r['comb_c_max'] is None or r['comb_p_max'] is None or max(r['comb_c_max'], r['comb_p_max']) < VISIBLE:
                continue
            if abs(d_of(rows, f, 'max')) > a:
                by_max += 1
            else:
                by_mean += 1
                mean_p += t == 'p'
        print('  %-30s max で決まった=%4d mean に回った=%3d (うち p が正解 %d)' % (name, by_max, by_mean, mean_p))


def report_honpen():
    print('[結果5] 台本のない 1920 と 1440 の本編 (各 600 フレーム)。位相は sad_fs の余りごとの中央値が最小の余りで決め (縞は使わない)、その余りと次の余りを p の正解とする。sad_frame が全体の中央値の 10 倍を超えるフレームは SC として除く')
    for name in ('1920-honpen.csv', '1440-honpen.csv'):
        rows = load(str(DATA / name))
        frames = sorted(rows)
        median = statistics.median(rows[f]['sad_frame'] for f in frames if rows[f]['sad_frame'] is not None)
        sc = {f for f in frames if rows[f]['sad_frame'] is not None and rows[f]['sad_frame'] > 10 * median}
        usable = [f for f in frames if f not in sc and rows[f]['sad_fs'] is not None]
        medians = [statistics.median(rows[f]['sad_fs'] for f in usable if f % 5 == r) for r in range(5)]
        res = medians.index(min(medians))
        truth = {f: ('p' if f % 5 in (res, (res + 1) % 5) else 'c') for f in usable}
        print('  %s 最小の余り=%d (最小/2番目 %.2f) SC=%s' % (name, res, min(medians) / sorted(medians)[1], sorted(sc)))
        for label, chooser in (('絶対 0.6', choose_abs(0.6)), ('mean 余白 0.05', choose_mean(0.05)), ('max 余白 0.10', choose_max(0.1)),
                               ('相対 max 0.15 → mean 0.05', choose_relative(0.15, 0.05)), ('相対 max 0.15 → mean 0.10', choose_relative(0.15, 0.1))):
            frames_n, wrong, visible, c_for_p, p_for_c = score(rows, truth, sc, chooser)
            print('    %-28s frames=%d wrong=%d visible=%d (p のはずが c=%d、c のはずが p=%d)' % (label, frames_n, wrong, visible, c_for_p, p_for_c))


def main():
    datasets = build_datasets()
    print('[データ] ' + ' / '.join('%s %d フレーム' % (n, len([f for f in t if f in r and f not in e])) for n, (r, t, e) in datasets.items()))
    report_separation(datasets)
    report_rules(datasets)
    report_flips(datasets)
    report_fallback(datasets)
    report_honpen()


if __name__ == '__main__':
    main()
