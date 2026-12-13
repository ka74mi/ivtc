from analyze_still_scene import load

TT = '2:2'

SYNTH = {
    'v1': ('mixed-cadence.csv', [300, 91, 120, 301, 90, 120], [True, True, False, True, True, False]),
    'v2': ('mixed-cadence-v2.csv', [301, 150, 150, 120, 151, 100, 100, 90, 100, 120], [True, True, True, False, True, True, True, False, True, False]),
    'v3': ('test_mouth_v3.csv', [150, 150, 150, 120, 150, 150], [True, True, True, False, True, True]),
}


def script_spans(frames, three_two):
    spans = []
    start = 0
    for n, t in zip(frames, three_two):
        spans.append((start, start + n - 1, (start - 1) % 5 if t else TT))
        start += n
    return spans


SPANS = {
    **{file: script_spans(frames, three_two) for file, frames, three_two in SYNTH.values()},
    'cm-break.csv': [(0, 149, 2), (151, 300, 2), (301, 750, TT), (751, 1199, TT), (2099, 2548, TT), (2549, 2995, TT), (2996, 3447, TT), (3448, 3898, 1), (3899, 4045, 3), (4047, 4184, 3)],
    'honpen-to-cm.csv': [(0, 232, 0), (234, 323, 0), (324, 597, TT)],
    'cm-to-honpen.csv': [(160, 311, TT), (312, 591, 4)],
    'out.csv': [(142, 593, 3)],
    'A.csv': [(0, 137, 0), (139, 597, 0)],
    'yukkuri.csv': [(36, 415, 1)],
    '1920-honpen.csv': [(0, 599, None)],
    '1440-honpen.csv': [(0, 599, None)],
    'low-motion-honpen.csv': [(0, 895, 3)],
    'low-motion-cm.csv': [(14, 440, TT)],
}

SC_ANNOTATIONS = {
    'cm-break.csv': [151, 301, 751, 1200, 2099, 2549, 2996, 3448, 3899, 4047],
    'out.csv': [54, 142, 215, 409, 542],
    'A.csv': [139, 364, 461, 554],
    'honpen-to-cm.csv': [234, 324],
    'cm-to-honpen.csv': [160, 312],
}

PHASE = {
    'cm-break': 'cm-break.csv',
    'out': 'out.csv',
    'A': 'A.csv',
    'honpen-to-cm': 'honpen-to-cm.csv',
    'cm-to-honpen': 'cm-to-honpen.csv',
    'v1': 'mixed-cadence.csv',
    'v2': 'mixed-cadence-v2.csv',
    'v3': 'test_mouth_v3.csv',
    'yukkuri': 'yukkuri.csv',
    'low-motion-honpen': 'low-motion-honpen.csv',
    'low-motion-cm': 'low-motion-cm.csv',
}


def to_list(rows):
    return [rows.get(f) for f in range(max(rows) + 1)]


def load_rows(data_dir, file):
    return to_list(load(str(data_dir / file)))


def spans_labels(n, spans):
    labels = [None] * n
    for a, b, v in spans:
        for f in range(a, min(b, n - 1) + 1):
            labels[f] = v
    return labels


def boundaries(frames):
    out = []
    pos = 0
    for n in frames[:-1]:
        pos += n
        out.append(pos)
    return out


def phase_datasets(data_dir):
    result = {}
    for name, file in PHASE.items():
        rows = load_rows(data_dir, file)
        result[name] = (rows, spans_labels(len(rows), SPANS[file]), SC_ANNOTATIONS.get(file))
    return result
