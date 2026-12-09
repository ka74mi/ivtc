import statistics
import sys
from pathlib import Path

from analyze_still_scene import candidate_phases, load

TT = '2:2'
FLOOR_N = 20
SC_THETA = 20.0
SC_RATIO = 3.0
SC_BASE_N = 8
WINDOW = 31
DEFAULT = dict(T=0.6, rho=2.0, K=2, L=4, cap=16, alpha=0.5, W=WINDOW)

REAL = {
    'cm-break': ('cm-break.csv', 4185, [(0, 149, 2), (151, 300, 2), (301, 750, TT), (751, 1199, TT), (2099, 2548, TT), (2549, 2995, TT), (2996, 3447, TT), (3448, 3898, 1), (3899, 4045, 3), (4047, 4184, 3)], [151, 301, 751, 1200, 2099, 2549, 2996, 3448, 3899, 4047]),
    'out': ('out.csv', 594, [(142, 593, 3)], [54, 142, 215, 409, 542]),
    'A': ('A.csv', 598, [(0, 137, 0), (139, 597, 0)], [139, 364, 461, 554]),
    'honpen-to-cm': ('honpen-to-cm.csv', 598, [(0, 232, 0), (234, 323, 0)], [234, 324]),
    'cm-to-honpen': ('cm-to-honpen.csv', 592, [(312, 591, 4)], [160, 312]),
}
SYNTH = {
    'v2': ('mixed-cadence-v2.csv', [301, 150, 150, 120, 151, 100, 100, 90, 100, 120], [True, True, True, False, True, True, True, False, True, False]),
    'v3': ('test_mouth_v3.csv', [150, 150, 150, 120, 150, 150], [True, True, True, False, True, True]),
}


def to_list(rows):
    return [rows.get(f) for f in range(max(rows) + 1)]


def spans_labels(n, spans):
    labels = [None] * n
    for a, b, v in spans:
        for f in range(a, min(b, n - 1) + 1):
            labels[f] = v
    return labels


def synth_labels(frames, three_two):
    labels = []
    start = 0
    for n, t in zip(frames, three_two):
        labels.extend([(start - 1) % 5 if t else TT] * n)
        start += n
    return labels


def boundaries(frames):
    out = []
    pos = 0
    for n in frames[:-1]:
        pos += n
        out.append(pos)
    return out


def datasets(data_dir):
    result = {}
    for name, (file, n, spans, scs) in REAL.items():
        rows = to_list(load(str(data_dir / file)))
        result[name] = (rows, spans_labels(len(rows), spans), scs)
    for name, (file, frames, three_two) in SYNTH.items():
        rows = to_list(load(str(data_dir / file)))
        result[name] = (rows, synth_labels(frames, three_two), None)
    return result


def detect_sc(rows):
    sad = [r['sad_frame'] if r else None for r in rows]
    found = set()
    for f in range(1, len(rows)):
        s = sad[f]
        if s is None:
            continue
        prev = [x for x in sad[max(1, f - SC_BASE_N):f] if x is not None]
        base = statistics.median(prev) if prev else 0.0
        if s >= SC_THETA and s >= SC_RATIO * (base + 1.0):
            found.add(f)
    return found


def event_stream(rows, T, rho, sc):
    events = [None] * len(rows)
    hist_c = []
    hist_p = []
    for f, row in enumerate(rows):
        c, p = row['comb_c_max'], row['comb_p_max']
        thr = T
        if rho is not None and len(hist_c) >= 5:
            floor = min(statistics.median(hist_c[-FLOOR_N:]), statistics.median(hist_p[-FLOOR_N:]))
            thr = max(T, rho * floor)
        if c is not None and p is not None:
            hist_c.append(c)
            hist_p.append(p)
        if f in sc or c is None or p is None:
            continue
        if c > thr and p > thr:
            continue
        if c > thr:
            events[f] = candidate_phases('c', f)
        elif p > thr:
            events[f] = candidate_phases('p', f)
    return events


def run(events, sc, K, L, cap, alpha, burst=None):
    score = [0.0] * 5
    lock = None
    recent = []
    states = []
    for f, ev in enumerate(events):
        if f in sc:
            score = [s * alpha for s in score]
        if ev is not None:
            for r in range(5):
                score[r] = min(cap, score[r] + 1) if r in ev else max(0.0, score[r] - K)
        if burst is not None:
            m, w = burst
            recent.append(1 if lock is not None and ev is not None and lock not in ev else 0)
            recent = recent[-w:]
            if lock is not None and sum(recent) >= m:
                lock = None
                score = [0.0] * 5
                recent = []
        order = sorted(range(5), key=lambda r: -score[r])
        best, second = order[0], order[1]
        if lock is None:
            if score[best] - score[second] >= L:
                lock = best
        elif score[lock] <= 0:
            lock = None
        elif best != lock and score[best] - score[lock] >= L:
            lock = best
        states.append(lock)
    return states


def assign_segments(states, sc, W):
    n = len(states)
    out = [None] * n
    cuts = sorted(sc)
    for s, e in zip([0] + cuts, cuts + [n]):
        for i in range(s, e):
            out[i] = states[min(i + W, e - 1)]
    return out


def assign_contra(states, events, W):
    n = len(states)
    out = [None] * n
    last_bad = {}
    for r in range(5):
        last = -1
        series = []
        for f in range(n):
            if events[f] is not None and r not in events[f]:
                last = f
            series.append(last)
        last_bad[r] = series
    for i in range(n):
        for t in range(min(n - 1, i + W), i - 1, -1):
            lock = states[t]
            if lock is not None and last_bad[lock][t] < i:
                out[i] = lock
                break
    return out


def assign_confirm(states, events, W, H=6, eps=0.2):
    n = len(states)
    out = [None] * n
    cum_events = [0]
    cum_bad = {r: [0] for r in range(5)}
    for f in range(n):
        cum_events.append(cum_events[-1] + (1 if events[f] is not None else 0))
        for r in range(5):
            cum_bad[r].append(cum_bad[r][-1] + (1 if events[f] is not None and r not in events[f] else 0))
    for i in range(n):
        hi = min(n - 1, i + W)
        lo = min(hi, i + H)
        for t in range(hi, lo - 1, -1):
            lock = states[t]
            if lock is None:
                continue
            bad = cum_bad[lock][t + 1] - cum_bad[lock][i]
            total = cum_events[t + 1] - cum_events[i]
            if bad <= max(1, eps * total):
                out[i] = lock
                break
    return out


def tally(labels, assigned):
    r = dict(ok=0, wrong=0, unlocked=0, tt_locked=0)
    for label, a in zip(labels, assigned):
        if label is None:
            continue
        if label == TT:
            if a is not None:
                r['tt_locked'] += 1
        elif a is None:
            r['unlocked'] += 1
        elif a == label:
            r['ok'] += 1
        else:
            r['wrong'] += 1
    return r


def evaluate(data, T, rho, K, L, cap, alpha, W, oracle=False, assigner='segments', burst=None):
    total = dict(ok=0, wrong=0, unlocked=0, tt_locked=0)
    per = {}
    for name, (rows, labels, annotated) in data.items():
        sc = set(annotated) if oracle and annotated is not None else detect_sc(rows)
        events = event_stream(rows, T, rho, sc)
        states = run(events, sc, K, L, cap, alpha, burst)
        if assigner == 'segments':
            assigned = assign_segments(states, sc, W)
        elif assigner == 'contra':
            assigned = assign_contra(states, events, W)
        else:
            assigned = assign_confirm(states, events, W)
        per[name] = tally(labels, assigned)
        for k in total:
            total[k] += per[name][k]
    return total, per


def fmt(r):
    return '正しい %4d、誤り %3d、ロックなし %4d、2:2 でロック %3d' % (r['ok'], r['wrong'], r['unlocked'], r['tt_locked'])


def report_data(data):
    n32 = sum(1 for _, labels, _ in data.values() for x in labels if x is not None and x != TT)
    n22 = sum(1 for _, labels, _ in data.values() for x in labels if x == TT)
    print('[データ] ' + '、'.join('%s=%d' % (k, len(v[0])) for k, v in data.items()))
    print('[データ] 3:2 の正解のあるフレーム=%d、2:2 のフレーム=%d' % (n32, n22))
    for name, (rows, labels, annotated) in data.items():
        if annotated is None:
            continue
        found = detect_sc(rows)
        hit = [a for a in annotated if any(abs(a - f) <= 1 for f in found)]
        extra = [f for f in sorted(found) if not any(abs(f - a) <= 1 for a in annotated)]
        print('[データ] SC 検出 %s: 注釈 %d 件のうち %d 件を検出、注釈外の検出 %d 件' % (name, len(annotated), len(hit), len(extra)))


def report_threshold(data):
    print('[結果1] 縞のイベントのしきい値 (床の ρ 倍と 0.6 の大きい方、ρ なしは固定 0.6)')
    for rho in (None, 1.5, 2.0, 3.0):
        total, per = evaluate(data, **dict(DEFAULT, rho=rho))
        print('  ρ=%-4s 全体: %s' % (rho, fmt(total)))
        print('         v2: %s' % fmt(per['v2']))
    rows = data['v2'][0]
    ratio = [rows[f]['comb_c_max'] for f in range(1, len(rows)) if rows[f]['comb_c_max'] is not None]
    print('  v2 の c の最小値=%.3f、最大値=%.3f' % (min(ratio), max(ratio)))


def report_lock(data):
    print('[結果2] ロックの条件の感度 (ほかは初期値)')
    for K in (1, 2, 3):
        total, _ = evaluate(data, **dict(DEFAULT, K=K))
        print('  K=%d: %s' % (K, fmt(total)))
    for L in (2, 3, 4, 6):
        total, _ = evaluate(data, **dict(DEFAULT, L=L))
        print('  L=%d: %s' % (L, fmt(total)))
    for cap in (8, 16, 40):
        total, _ = evaluate(data, **dict(DEFAULT, cap=cap))
        print('  cap=%d: %s' % (cap, fmt(total)))


def report_carry(data):
    print('[結果3] SC でのスコアの持ち越し α')
    for alpha in (0.0, 0.5, 1.0):
        total, _ = evaluate(data, **dict(DEFAULT, alpha=alpha))
        print('  α=%.1f: %s' % (alpha, fmt(total)))


def report_window(data):
    print('[結果4] 遡りの窓の長さ')
    for W in (0, WINDOW):
        total, _ = evaluate(data, **dict(DEFAULT, W=W))
        print('  W=%d: %s' % (W, fmt(total)))


def report_per_dataset(data):
    print('[結果5] データごとの内訳 (初期値)')
    for oracle in (False, True):
        _, per = evaluate(data, **dict(DEFAULT, oracle=oracle))
        print('  SC=%s' % ('注釈' if oracle else '検出'))
        for name, r in per.items():
            print('    %-13s %s' % (name, fmt(r)))


def report_undetected(data):
    print('[結果6] 検出できない境界と、対策の比較')
    for name, (file, frames, three_two) in SYNTH.items():
        rows = data[name][0]
        found = detect_sc(rows)
        bs = boundaries(frames)
        missed = [b for b in bs if not any(abs(b - f) <= 1 for f in found)]
        print('  %s の台本の境界 %d 件のうち、SC として検出できなかったもの %d 件: %s' % (name, len(bs), len(missed), missed))
    for label, kw in [
        ('SC の区間で遡る (初期値)', dict()),
        ('矛盾するイベントまで遡る', dict(assigner='contra')),
        ('先でも保たれることを確認する', dict(assigner='confirm')),
        ('矛盾が 8 フレームに 3 回で解除', dict(burst=(3, 8))),
    ]:
        total, per = evaluate(data, **dict(DEFAULT, **kw))
        print('  %-28s %s' % (label, fmt(total)))


def frame_runs(indexes):
    out = []
    start = prev = None
    for i in indexes:
        if start is None:
            start = prev = i
        elif i == prev + 1:
            prev = i
        else:
            out.append((start, prev))
            start = prev = i
    if start is not None:
        out.append((start, prev))
    return out


def report_positions(data):
    print('[結果7] 誤りなどの位置 (初期値、SC=検出)')
    for name in ('cm-break', 'v2', 'v3'):
        rows, labels, annotated = data[name]
        sc = detect_sc(rows)
        events = event_stream(rows, DEFAULT['T'], DEFAULT['rho'], sc)
        states = run(events, sc, DEFAULT['K'], DEFAULT['L'], DEFAULT['cap'], DEFAULT['alpha'])
        assigned = assign_segments(states, sc, DEFAULT['W'])
        pairs = list(enumerate(zip(labels, assigned)))
        wrong = [i for i, (l, a) in pairs if l not in (None, TT) and a is not None and a != l]
        unlocked = [i for i, (l, a) in pairs if l not in (None, TT) and a is None]
        tt_locked = [i for i, (l, a) in pairs if l == TT and a is not None]
        print('  %-8s 誤り %s、ロックなし %s、2:2 でロック %s' % (name, frame_runs(wrong), frame_runs(unlocked), frame_runs(tt_locked)))


def main(data_dir):
    data = datasets(Path(data_dir))
    report_data(data)
    report_threshold(data)
    report_lock(data)
    report_carry(data)
    report_window(data)
    report_per_dataset(data)
    report_undetected(data)
    report_positions(data)


if __name__ == '__main__':
    main(sys.argv[1])
