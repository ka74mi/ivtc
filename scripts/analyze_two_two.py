import sys
from pathlib import Path

from analyze_phase_confidence import DEFAULT, WINDOW, assign_segments, datasets, detect_sc, event_stream, fmt, run, tally, to_list
from analyze_still_scene import load
from analyze_weave_selection import choose_relative, d_of

A, B = 0.15, 0.10
VISIBLE = 0.6
COUNT = 8

SPANS = {
    'mixed-cadence.csv': [(0, 299, 3), (300, 390, 3), (391, 510, 2), (511, 811, 3), (812, 901, 3), (902, 1021, 2)],
    'mixed-cadence-v2.csv': [(0, 300, 3), (301, 450, 3), (451, 600, 3), (601, 720, 2), (721, 871, 3), (872, 971, 3), (972, 1071, 3), (1072, 1161, 2), (1162, 1261, 3), (1262, 1381, 2)],
    'test_mouth_v3.csv': [(0, 149, 3), (150, 299, 3), (300, 449, 3), (450, 569, 2), (570, 719, 3), (720, 869, 3)],
    'cm-break.csv': [(0, 149, 3), (151, 300, 3), (301, 750, 2), (751, 1199, 2), (2099, 2548, 2), (2549, 2995, 2), (2996, 3447, 2), (3448, 3898, 3), (3899, 4045, 3), (4047, 4184, 3)],
    'honpen-to-cm.csv': [(0, 232, 3), (234, 323, 3), (324, 597, 2)],
    'cm-to-honpen.csv': [(160, 311, 2), (312, 591, 3)],
    'out.csv': [(142, 593, 3)],
    'A.csv': [(0, 137, 3), (139, 597, 3)],
    'yukkuri.csv': [(36, 415, 3)],
    '1920-honpen.csv': [(0, 599, 3)],
    '1440-honpen.csv': [(0, 599, 3)],
    'low-motion-honpen.csv': [(0, 895, 3)],
    'low-motion-cm.csv': [(14, 440, 2)],
}

SECTIONS = {
    'low-motion-honpen.csv': [(0, 175), (177, 466), (468, 518), (519, 576), (578, 658), (659, 716), (718, 880), (882, 895)],
    'low-motion-cm.csv': [(0, 13), (14, 284), (285, 305), (306, 329), (330, 385), (386, 440)],
}


def relative(th=VISIBLE, a=A, b=B):
    def classify(rows, f):
        row = rows[f]
        if row is None or row['comb_c_max'] is None or row['comb_p_max'] is None:
            return None
        if th is not None and max(row['comb_c_max'], row['comb_p_max']) < th:
            return None
        one = {f: row}
        for key, margin in (('max', a), ('mean', b)):
            d = d_of(one, f, key)
            if d > margin:
                return 'xo'
            if d < -margin:
                return 'ox'
        return None
    return classify


def weave_rule(rows, f):
    row = rows[f]
    if row is None or row['comb_c_max'] is None or row['comb_p_max'] is None:
        return None
    if max(row['comb_c_max'], row['comb_p_max']) < VISIBLE:
        return None
    return 'xo' if choose_relative(A, B)({f: row}, f) == 'p' else 'ox'


def flags(rows, sc, classify, count=COUNT, reset=True):
    cuts = sc if reset else set()
    out = [False] * len(rows)
    start, ox, hit = 0, 0, None

    def mark(end):
        if hit is not None:
            for i in range(start, end):
                out[i] = hit <= i + WINDOW

    for f in range(len(rows)):
        kind = None if f in sc else classify(rows, f)
        if f in cuts or kind == 'xo':
            mark(f)
            start, ox, hit = f if f in cuts else f + 1, 0, None
        elif kind == 'ox':
            ox += 1
            if ox >= count and hit is None:
                hit = f
    mark(len(rows))
    return out


def longest_ox(rows, sc, classify, span):
    ox = longest = 0
    for f in range(span[0], min(span[1], len(rows) - 1) + 1):
        kind = None if f in sc else classify(rows, f)
        if f in sc or kind == 'xo':
            ox = 0
        elif kind == 'ox':
            ox += 1
            longest = max(longest, ox)
    return longest


def states(rows, sc):
    events = event_stream(rows, DEFAULT['T'], DEFAULT['rho'], sc)
    locks = run(events, sc, DEFAULT['K'], DEFAULT['L'], DEFAULT['cap'], DEFAULT['alpha'])
    return events, assign_segments(locks, sc, DEFAULT['W'])


def report(title, labelled, files, classify, count=COUNT, reset=True):
    total = dict(ok=0, wrong=0, unlocked=0, tt_locked=0)
    for rows, labels, _ in labelled.values():
        sc = detect_sc(rows)
        marked = flags(rows, sc, classify, count, reset) if classify else [False] * len(rows)
        assigned = [None if m else v for m, v in zip(marked, states(rows, sc)[1])]
        for key, value in tally(labels, assigned).items():
            total[key] += value
    false, missed, longest = {}, {}, 0
    for name, spans in SPANS.items():
        if not classify:
            break
        rows = files[name]
        sc = detect_sc(rows)
        marked = flags(rows, sc, classify, count, reset)
        for a, b, cadence in spans:
            frames = range(a, min(b, len(rows) - 1) + 1)
            if cadence == 3:
                false[name] = false.get(name, 0) + sum(marked[f] for f in frames)
                longest = max(longest, longest_ox(rows, sc, classify, (a, b)))
            else:
                missed[name] = missed.get(name, 0) + sum(not marked[f] for f in frames)
    print('  %s' % title)
    print('    位相推定: %s' % fmt(total))
    if classify:
        print('    3:2 を 2:2 と判定: %s' % {k: v for k, v in false.items() if v})
        print('    2:2 で未判定: %s' % {k: v for k, v in missed.items() if v})
        print('    3:2 の区間の ox の最大連続数: %d' % longest)


def report_sections(files):
    print('[結果6] 追加データの区間ごとの内訳 (下限値 %.1f、判定回数 %d)' % (VISIBLE, COUNT))
    classify = relative()
    for name, sections in SECTIONS.items():
        rows = files[name]
        sc = detect_sc(rows)
        events, assigned = states(rows, sc)
        marked = flags(rows, sc, classify)
        print('  %s: frame 数=%d、SC=%s' % (name, len(rows), sorted(sc)))
        for a, b in sections:
            frames = range(a, b + 1)
            kinds = [None if f in sc else classify(rows, f) for f in frames]
            print('    %3d-%3d: 枚数=%3d 縞のイベント=%3d xo=%3d ox=%3d 2:2 判定=%3d 位相=%s xo の余り=%s ox の余り=%s' % (
                a, b, len(frames), sum(events[f] is not None for f in frames), kinds.count('xo'), kinds.count('ox'),
                sum(marked[f] for f in frames), sorted({assigned[f] for f in frames}, key=str),
                sorted({f % 5 for f, k in zip(frames, kinds) if k == 'xo'}), sorted({f % 5 for f, k in zip(frames, kinds) if k == 'ox'})))
    rows = files['low-motion-honpen.csv']
    print('  low-motion-honpen.csv の sad_frame: %s' % ', '.join('%d=%.3f' % (f, rows[f]['sad_frame']) for f in (718, 881, 882)))
    rows = files['low-motion-cm.csv']
    plain = relative(th=None)
    sc = detect_sc(rows)
    found = [f for f in range(len(rows)) if f not in sc and plain(rows, f) == 'xo']
    print('  low-motion-cm.csv の下限値なしの xo: %s' % ', '.join('%d (c=%.2f p=%.2f)' % (f, rows[f]['comb_c_max'], rows[f]['comb_p_max']) for f in found))


def main():
    data_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / 'docs' / 'data'
    labelled = datasets(data_dir)
    files = {name: to_list(load(str(data_dir / name))) for name in SPANS}
    report('2:2 判定なし', labelled, files, None)
    print('[結果1] 分類の方法 (判定回数 %d)' % COUNT)
    report('weave の選択規則を流用', labelled, files, weave_rule)
    report('相対比較、下限値なし', labelled, files, relative(th=None))
    print('[結果2] 縞量の下限値 (判定回数 %d)' % COUNT)
    for th in (0.6, 0.8, 1.0):
        report('下限値 %.1f' % th, labelled, files, relative(th=th))
    print('[結果3] 判定回数 (下限値 %.1f)' % VISIBLE)
    for count in (6, 8, 10):
        report('判定回数 %d' % count, labelled, files, relative(), count=count)
    print('[結果4] SC で数え直さない場合')
    report('数え直さない', labelled, files, relative(), reset=False)
    print('[結果5] 判定マージン (max, mean)')
    for a, b in ((0.10, 0.05), (0.15, 0.10), (0.15, 0.15), (0.20, 0.10)):
        report('(%.2f, %.2f)' % (a, b), labelled, files, relative(a=a, b=b))
    report_sections(files)


if __name__ == '__main__':
    main()
