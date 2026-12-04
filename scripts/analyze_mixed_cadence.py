import collections
import statistics
import sys

from analyze_still_scene import load

TOTAL_FRAMES = 1022
SEGMENTS = [
    ('v0', '3:2', 0, 299),
    ('v1', '3:2', 300, 390),
    ('v2', '2:2', 391, 510),
    ('v3', '3:2', 511, 811),
    ('v4', '3:2', 812, 901),
    ('v5', '2:2', 902, 1021),
]
BOUNDARIES = (300, 391, 511, 812, 902)
SCENE_CHANGES = (511, 812)
LOW_RATIO = 0.35
SCENE_CHANGE_RATIO = 10


def report_data(rows):
    frames = sorted(rows)
    contiguous = frames == list(range(frames[0], frames[-1] + 1))
    print('[データ] 行数=%d (期待 %d) 最初の frame=%d 最後の frame=%d 連続=%s' % (len(frames), TOTAL_FRAMES, frames[0], frames[-1], contiguous))


def report_duplicates(rows):
    print('[結果1] sad_fs が小さいフレームの余り (しきい値は区間の中央値の %.2f 倍)。3:2 は各区間が位相 0 から始まるので、予測の余りは (先頭の frame + 2) %% 5' % LOW_RATIO)
    for label, kind, a, b in SEGMENTS:
        frames = range(max(a, 1), b + 1)
        median = statistics.median(rows[f]['sad_fs'] for f in frames)
        low = [f for f in frames if rows[f]['sad_fs'] < LOW_RATIO * median]
        counts = dict(sorted(collections.Counter(f % 5 for f in low).items()))
        if kind == '2:2':
            expected_text, ok = '小さいフレームなし', not low
        else:
            expected = (a + 2) % 5
            expected_text = '余り %d の %d フレーム' % (expected, sum(1 for f in frames if f % 5 == expected))
            ok = set(counts) == {expected} and len(low) == sum(1 for f in frames if f % 5 == expected)
        print('  %s (%s) frame %d-%d 中央値=%.2f 小さいフレーム=%d 余りごとの数=%s 予測=%s %s' % (label, kind, a, b, median, len(low), counts, expected_text, 'OK' if ok else 'NG'))


def report_boundaries(rows):
    median = statistics.median(r['sad_frame'] for r in rows.values() if r['sad_frame'] is not None)
    print('[結果2] 区間の境目の sad_frame (前の frame、その frame、次の frame) と平均輝度の変化。全体の sad_frame の中央値=%.2f、その %d 倍を超えたら SC とみなす' % (median, SCENE_CHANGE_RATIO))
    for f in BOUNDARIES:
        sc = rows[f]['sad_frame'] > SCENE_CHANGE_RATIO * median
        expected = f in SCENE_CHANGES
        print('  %d: %.3f %.3f %.3f 平均輝度の変化=%.2f SC=%s 予測=%s %s' % (f, rows[f - 1]['sad_frame'], rows[f]['sad_frame'], rows[f + 1]['sad_frame'], abs(rows[f]['mean_luma'] - rows[f - 1]['mean_luma']), sc, expected, 'OK' if sc == expected else 'NG'))


def report_comb(rows):
    print('[結果3] 縞量 comb_c_mean と comb_p_mean の中央値 (c が p の 2 倍を超えるフレームを数える。3:2 の区間は I フレームが 2/5 あるが、この映像は動きが弱く、4 割弱になる)')
    for label, kind, a, b in SEGMENTS:
        frames = range(max(a, 1), b + 1)
        c = statistics.median(rows[f]['comb_c_mean'] for f in frames)
        p = statistics.median(rows[f]['comb_p_mean'] for f in frames)
        combed = sum(1 for f in frames if rows[f]['comb_c_mean'] > 2 * rows[f]['comb_p_mean'])
        print('  %s (%s) c=%.4f p=%.4f c>2p=%d/%d' % (label, kind, c, p, combed, len(frames)))


def main(path):
    rows = load(path)
    report_data(rows)
    report_duplicates(rows)
    report_boundaries(rows)
    report_comb(rows)


if __name__ == '__main__':
    main(sys.argv[1])
