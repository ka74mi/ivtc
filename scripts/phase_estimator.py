import statistics

from analyze_still_scene import candidate_phases
from datasets import TT

FLOOR_N = 20
SC_THETA = 20.0
SC_RATIO = 3.0
SC_BASE_N = 8
WINDOW = 31
DEFAULT = dict(T=0.6, rho=2.0, K=2, L=4, cap=16, alpha=0.5, W=WINDOW)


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
