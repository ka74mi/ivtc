import sys
from pathlib import Path

from datasets import SYNTH, TT, boundaries, phase_datasets
from phase_estimator import DEFAULT, WINDOW, assign_segments, detect_sc, evaluate, event_stream, fmt, run

SYNTH_PHASE = {name: SYNTH[name] for name in ('v1', 'v2', 'v3')}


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
    for name, (file, frames, three_two) in SYNTH_PHASE.items():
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
    for name in ('cm-break', 'v1', 'v2', 'v3'):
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
    data = phase_datasets(Path(data_dir))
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
