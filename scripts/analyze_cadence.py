import csv, io, math, statistics as st, sys

THRESHOLD = 1.0
WINDOW = 6
EXPECTED = ['oo', 'ox', 'ox', 'xo', 'xo']
MIN_MOTION = 2.0

def load(path):
    lines = open(path, encoding='utf-8').read().splitlines()
    start = next(i for i, l in enumerate(lines) if l.startswith('frame,'))
    rows = list(csv.DictReader(io.StringIO('\n'.join(lines[start:]))))
    for r in rows:
        for k in r:
            r[k] = int(r[k]) if k == 'frame' else (float(r[k]) if r[k] != '' else None)
    return rows

def symbols(rows):
    out = []
    for r in rows:
        c = 'o' if r['comb_c_max'] < THRESHOLD else 'x'
        p = '-' if r['comb_p_max'] is None else ('o' if r['comb_p_max'] < THRESHOLD else 'x')
        out.append(c + p)
    return out

def consistent(expected, observed):
    if expected == 'oo':
        return observed == 'oo'
    return observed in (expected, 'oo')

def anchors(sym):
    n = len(sym)
    result = []
    for i in range(n):
        scores = []
        for a in range(5):
            mismatches = 0
            for j in range(max(0, i - WINDOW), min(n, i + WINDOW + 1)):
                if sym[j] in ('x-', 'xx'):
                    continue
                if not consistent(EXPECTED[(j - a) % 5], sym[j]):
                    mismatches += 1
            scores.append(mismatches)
        best = min(scores)
        arg = [a for a in range(5) if scores[a] == best]
        result.append(arg[0] if len(arg) == 1 and best <= 1 else None)
    return result

def percentile(values, q):
    v = sorted(values)
    return v[math.ceil(q * len(v)) - 1]

def xx_selection(rows, sym, anc):
    chosen = []
    matched = 0
    for i, s in enumerate(sym):
        if s != 'xx' or anc[i] is None:
            continue
        pos = (i - anc[i]) % 5
        pick = 'comb_c' if rows[i]['comb_c_mean'] < rows[i]['comb_p_mean'] else 'comb_p'
        expected = {0: None, 1: 'comb_c', 2: 'comb_c', 3: 'comb_p', 4: 'comb_p'}[pos]
        if expected is None or expected == pick:
            matched += 1
        chosen.append(rows[i][pick + '_max'])
    return len(chosen), matched, sorted(chosen)

def analyze(path):
    rows = load(path)
    sym = symbols(rows)
    anc = anchors(sym)
    n = len(rows)
    pos = [None if anc[i] is None else (i - anc[i]) % 5 for i in range(n)]
    out = {'frames': n}
    clean = []
    xx = [i for i, s in enumerate(sym) if s == 'xx']
    for i, r in enumerate(rows):
        if pos[i] is None or r['comb_p_max'] is None or sym[i] in ('xx', 'x-'):
            continue
        if not consistent(EXPECTED[pos[i]], sym[i]):
            continue
        c, p = r['comb_c_max'], r['comb_p_max']
        if pos[i] == 0:
            clean += [c, p]
        elif pos[i] in (1, 2):
            clean.append(c)
        else:
            clean.append(p)
    out['xx'] = len(xx)
    out['undecided'] = sum(a is None for a in anc)
    out['xx_selection'] = xx_selection(rows, sym, anc)
    out['clean'] = (len(clean), percentile(clean, .5), percentile(clean, .99), max(clean))

    def is_dup(j, field):
        return pos[j] is not None and ((field == 'sad_fs' and pos[j] == 3) or (field == 'sad_ss' and pos[j] == 0))

    dup, non = [], []
    for i in range(2, n):
        if pos[i] is None:
            continue
        scale_values = []
        for j in range(max(1, i - WINDOW), min(n, i + WINDOW + 1)):
            if pos[j] is None:
                continue
            for field in ('sad_fs', 'sad_ss'):
                if not is_dup(j, field):
                    scale_values.append(rows[j][field])
        if not scale_values:
            continue
        scale = st.median(scale_values)
        if scale < MIN_MOTION:
            continue
        for field in ('sad_fs', 'sad_ss'):
            ratio = rows[i][field] / scale
            (dup if is_dup(i, field) else non).append(ratio)
    out['dup'] = dup
    out['non'] = non
    return out

EVENT_WINDOW = 8
EVENT_RATIO = 0.25
SC_FACTOR = 4
SC_MIN = 20.0

def repeat_events(rows):
    n = len(rows)
    top, bottom = [], []
    for i in range(1, n):
        values = [rows[j][k] for j in range(max(1, i - EVENT_WINDOW), min(n, i + EVENT_WINDOW + 1)) for k in ('sad_fs', 'sad_ss')]
        scale = st.median(values)
        if scale < MIN_MOTION:
            continue
        if rows[i]['sad_frame'] >= 1.8 * scale:
            continue
        if rows[i]['sad_fs'] < EVENT_RATIO * scale:
            top.append(i)
        if rows[i]['sad_ss'] < EVENT_RATIO * scale:
            bottom.append(i)
    return top, bottom

def scene_change_candidates(rows):
    values = [r['sad_frame'] for r in rows if r['sad_frame'] is not None]
    median = st.median(values)
    return [i for i in range(1, len(rows)) if rows[i]['sad_frame'] > SC_FACTOR * median and rows[i]['sad_frame'] > SC_MIN], median

def report(path):
    import collections
    r = analyze(path)
    rows = load(path)
    d, nn = r['dup'], r['non']
    print(path)
    print('  frames=%d  xx(c and p both >= %.1f)=%d' % (r['frames'], THRESHOLD, r['xx']))
    print('  expected-clean candidate max: n=%d median=%.3f p99=%.3f max=%.3f' % r['clean'])
    print('  phase undecided frames=%d' % r['undecided'])
    total, matched, chosen = r['xx_selection']
    print('  xx frames with decided phase=%d, mean-based choice matches expectation=%d, chosen max values=%s' % (total, matched, ['%.2f' % v for v in chosen]))
    if d and nn:
        print('  dup ratio: n=%d median=%.3f p95=%.3f max=%.3f' % (len(d), percentile(d, .5), percentile(d, .95), max(d)))
        print('  non-dup ratio: n=%d min=%.3f p5=%.3f median=%.3f' % (len(nn), min(nn), percentile(nn, .05), percentile(nn, .5)))
        for t in (0.25, 0.5):
            print('  ratio<=%.2f: dup %d/%d, non-dup %d/%d' % (t, sum(x <= t for x in d), len(d), sum(x <= t for x in nn), len(nn)))
    top, bottom = repeat_events(rows)
    for label, events in (('top', top), ('bottom', bottom)):
        if events:
            residue, count = collections.Counter(e % 5 for e in events).most_common(1)[0]
            print('  %s repeat events=%d, most common residue mod 5=%d (%d events)' % (label, len(events), residue, count))
    candidates, median = scene_change_candidates(rows)
    print('  scene change candidates=%d (median sad_frame=%.2f)' % (len(candidates), median))

if __name__ == '__main__':
    for path in sys.argv[1:]:
        report(path)
