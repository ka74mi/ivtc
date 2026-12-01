import csv, io, os, sys

THRESHOLD = 1.0

CONFIG = {
    'OP.csv': {'sc': 15, 'segments': [('前半 (frame 1〜14)', 1, 14, ()), ('後半 (frame 16〜30)', 16, 30, ())]},
    'ED.csv': {'sc': 16, 'segments': [('前半 (frame 1〜15)', 1, 15, ()), ('後半 (frame 17〜33、D を除く)', 17, 33, (21,))]},
}


def load(path):
    lines = open(path, encoding='utf-8').read().splitlines()
    start = next(i for i, l in enumerate(lines) if l.startswith('frame,'))
    labels = next((l.replace('(SC)', '') for l in lines[:start] if l and set(l) <= set('IPDSC()')), '')
    rows = {}
    for r in csv.DictReader(io.StringIO('\n'.join(lines[start:]))):
        rows[int(r['frame'])] = {k: (float(v) if v != '' else None) for k, v in r.items() if k != 'frame'}
    return labels, rows


def symbol(rows, f):
    c, p = rows[f]['comb_c_max'], rows[f]['comb_p_max']
    if p is None:
        return 'x-' if c >= THRESHOLD else 'o-'
    return ('x' if c >= THRESHOLD else 'o') + ('x' if p >= THRESHOLD else 'o')


def span(values):
    values = list(values)
    return (min(values), max(values)) if values else (None, None)


def fmt(pair, digits=3):
    return 'なし' if pair[0] is None else '%.*f〜%.*f' % (digits, pair[0], digits, pair[1])


def report(name, labels, rows, config):
    n = len(rows)
    print('== %s: フレーム数=%d ラベルの文字数=%d' % (name, n, len(labels)))
    print('[データ] 記号 (c と p、閾値 %.1f): %s' % (THRESHOLD, '  '.join('%d:%s' % (f, symbol(rows, f)) for f in range(n))))
    mismatch = [f for f in range(n) if f < len(labels) and not (
        (labels[f] == 'I' and rows[f]['comb_c_max'] >= THRESHOLD) or (labels[f] in 'PD' and rows[f]['comb_c_max'] < THRESHOLD))]
    print('[結果1] c の max とラベル (I は 1.0 以上、P と D は 1.0 未満) が一致しないフレーム: %s' % mismatch)
    pd_c = [rows[f]['comb_c_max'] for f in range(n) if labels[f] in 'PD']
    i_c = [rows[f]['comb_c_max'] for f in range(n) if labels[f] == 'I']
    print('[結果1] c の max: P と D=%s、I=%s' % (fmt(span(pd_c)), fmt(span(i_c))))
    i_frames = [f for f in range(2, n) if labels[f] == 'I' and rows[f]['comb_p_max'] is not None]
    print('[結果1] I のフレーム (先頭 2 枚を除く %d 枚) の p の max: %s' % (len(i_frames), fmt(span(rows[f]['comb_p_max'] for f in i_frames))))
    all_max = [rows[f][k] for f in range(n) for k in ('comb_c_max', 'comb_p_max', 'comb_n_max') if rows[f][k] is not None]
    below = [v for v in all_max if v < THRESHOLD]
    above = [v for v in all_max if v >= THRESHOLD]
    print('[結果1] c/p/n の max: 1.0 未満の最大=%.3f、1.0 以上の最小=%.3f' % (max(below), min(above)))
    pd_mean = [rows[f]['comb_c_mean'] for f in range(n) if labels[f] in 'PD']
    i_mean = [rows[f]['comb_c_mean'] for f in range(n) if labels[f] == 'I']
    print('[結果1] c の mean: P と D=%s、I=%s' % (fmt(span(pd_mean), 4), fmt(span(i_mean), 4)))
    sc = config['sc']
    pre_i = [rows[f]['comb_c_mean'] for f in range(sc) if labels[f] == 'I']
    post_pd = [rows[f]['comb_c_mean'] for f in range(sc + 1, n) if labels[f] in 'PD']
    print('[結果1] SC の前の I の c の mean: %s、SC の後の P と D の c の mean の最大: %.4f' % (fmt(span(pre_i), 4), max(post_pd)))
    others = [rows[f]['sad_frame'] for f in range(1, n) if f != sc]
    print('[結果3] SC (frame %d): sad_frame=%.1f、他のフレームの最大=%.1f、mean_luma %.1f から %.1f' % (
        sc, rows[sc]['sad_frame'], max(others), rows[sc - 1]['mean_luma'], rows[sc]['mean_luma']))
    print('[結果3] SC のフレームの c/p/n の max: %.3f / %.3f / %.3f' % (rows[sc]['comb_c_max'], rows[sc]['comb_p_max'], rows[sc]['comb_n_max']))
    sym = {f: symbol(rows, f) for f in range(n)}
    starts = [f for f in range(1, n) if sym[f] == 'xo' and sym[f - 1] != 'xo']
    oo = [f for f in range(1, n) if sym[f] == 'oo']
    print('[結果2,4] I の始まり (xo の連続の先頭): %s、oo のフレーム: %s' % (starts, oo))
    for label, a, b, skip in config['segments']:
        fs_dup = [f for f in starts if a <= f <= b and f not in skip]
        ss_dup = [f for f in oo if a <= f <= b and f not in skip]
        dup = [rows[f]['sad_fs'] for f in fs_dup] + [rows[f]['sad_ss'] for f in ss_dup]
        rest = []
        for f in range(a, b + 1):
            if f in skip:
                continue
            if f not in fs_dup:
                rest.append(rows[f]['sad_fs'])
            if f not in ss_dup:
                rest.append(rows[f]['sad_ss'])
        print('[結果4] %s: 重複のフィールド %s (先 %s 後 %s)、それ以外の最小=%.3f 最大=%.3f' % (label, fmt(span(dup), 2), fs_dup, ss_dup, min(rest), max(rest)))
    if name == 'ED.csv':
        print('[結果4] frame 21: sad_fs=%.3f sad_ss=%.3f' % (rows[21]['sad_fs'], rows[21]['sad_ss']))


def main(paths):
    for p in paths:
        name = os.path.basename(p)
        if name in CONFIG:
            labels, rows = load(p)
            report(name, labels, rows, CONFIG[name])


if __name__ == '__main__':
    main(sys.argv[1:])
