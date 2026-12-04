## mixed-cadence-test-video

ffmpeg で作った、3:2 と 2:2 を 6 区間つないだ試作映像の作り方・正解表・確認結果。作成日は 2026-12-04。映像はユーザーが試作し、madVR で再生してケイデンスのロックが移り変わる様子を確認した [報告]。`scripts/make_test_video.py` で作る改良版 (v2) は `docs/mixed-cadence-test-video-v2.md` にある。このドキュメントは、同じ映像を ffmpeg 6.1.1 で再現して `ivtc-cli dump` に通し、区間ごとの位相と SC の有無を調べた結果である。

凡例: [確定] はコードとテストで確認済み、[仮説] は未検証の推測、[未確認] は未調査、[報告] はユーザーからの報告。

### 作り方

```
ffmpeg `
    -f lavfi -i "testsrc2=size=1440x1080:rate=24000/1001:duration=15" `
    -f lavfi -i "testsrc2=size=1440x1080:rate=24000/1001:duration=6" `
    -f lavfi -i "testsrc2=size=1440x1080:rate=30000/1001:duration=5" `
    -f lavfi -i "testsrc2=size=1440x1080:rate=24000/1001:duration=15" `
    -f lavfi -i "testsrc2=size=1440x1080:rate=24000/1001:duration=6" `
    -f lavfi -i "testsrc2=size=1440x1080:rate=30000/1001:duration=5" `
    -filter_complex "
        [0:v]telecine=pattern=23,trim=end_frame=300,setpts=PTS-STARTPTS[v0];
        [1:v]hue=h=90,telecine=pattern=23,trim=end_frame=91,setpts=PTS-STARTPTS[v1];
        [2:v]hue=h=180,trim=end_frame=120,setpts=PTS-STARTPTS[v2];
        [3:v]hflip,telecine=pattern=23,trim=end_frame=301,setpts=PTS-STARTPTS[v3];
        [4:v]hue=h=240,telecine=pattern=23,trim=end_frame=90,setpts=PTS-STARTPTS[v4];
        [5:v]hue=h=300,trim=end_frame=120,setpts=PTS-STARTPTS[v5];

        [v0][v1][v2][v3][v4][v5]
        concat=n=6:v=1:a=0,
        fps=30000/1001,
        format=yuv420p,
        setfield=tff[outv]
    " `
    -map "[outv]" `
    -an `
    -c:v mpeg2video `
    -profile:v main `
    -pix_fmt yuv420p `
    -flags +ilme+ildct `
    -b:v 12M `
    -minrate 12M `
    -maxrate 12M `
    -bufsize 2M `
    -g 15 `
    -aspect 16:9 `
    -color_primaries bt709 `
    -color_trc bt709 `
    -f mpegts `
    test_mixed_32_22.m2ts
```

- 3:2 の区間は、24000/1001 の `testsrc2` に `telecine=pattern=23` を掛けて作る。2:2 の区間は、30000/1001 の `testsrc2` をそのまま使う。
- 各区間は、自分の 3:2 の先頭 (位相 0) から始まる。5 で割り切れない長さ (91、301) の区間があるため、後続の区間の位相が前の区間に対してずれる。
- 解析用の CSV は、次のコマンドで作る (`ffmpeg` と `ivtc-cli` が必要)。

```
ffmpeg -i test_mixed_32_22.m2ts -an -fps_mode passthrough -pix_fmt nv12 -f rawvideo - \
  | ivtc-cli dump --width 1440 --height 1080 --field-order tff > mixed-cadence.csv
```

### 区間と正解表

位相の番号は `docs/synthetic-evaluation.md` の定義 (0〜4、位相 2 が先フィールドのダブり) と同じである。

| 区間 | frame | ケイデンス | 位相 0 の frame を 5 で割った余り | `sad_fs` が小さい余り | 輝度の SC |
| --- | --- | --- | --- | --- | --- |
| v0 | 0〜299 | 3:2 | 0 | 2 | (先頭) |
| v1 | 300〜390 | 3:2 | 0 | 2 | なし |
| v2 | 391〜510 | 2:2 | なし | なし | なし |
| v3 | 511〜811 | 3:2 | 1 | 3 | あり |
| v4 | 812〜901 | 3:2 | 2 | 4 | あり |
| v5 | 902〜1021 | 2:2 | なし | なし | なし |

- 総フレーム数は 300+91+120+301+90+120 の 1022。
- 3:2 の区間では、位相 2 と 3 のフレームだけ `comb_c` に縞が出て、位相 2 で `sad_fs` が小さくなる。つまり `sad_fs` が小さい余りは、(区間の先頭の frame + 2) を 5 で割った余りになる。
- 境目ごとに試せること: 300 は「位相が同じで SC なし」、391 は「3:2 から 2:2、SC なし」、511 は「2:2 から 3:2、位相 +1 で SC あり」、812 は「3:2 から 3:2 の直接の位相ジャンプ (+1)、SC あり」、902 は「3:2 から 2:2、SC なし」。

`docs/synthetic-evaluation.md` の台本 (`Segment`) では、全区間を `ThreeTwo { phase: 0 }` または `TwoTwo` とし、`frames` を表の長さ (300、91、120、301、90、120) にすれば、同じ正解になる。`scene` は区間ごとに違う値にする (評価器がソースを区間ごとに区別するため)。

### 確認結果

[確定] 実行は `python3 scripts/analyze_mixed_cadence.py docs/data/mixed-cadence.csv`。

- `ffprobe -count_frames` で 1022 フレーム、`field_order=tt` だった。`concat` や `fps` によるフレームの重複・欠落はない。
- `sad_fs` が小さいフレーム (区間の中央値の 0.35 倍未満) の余りは、正解表の予測と全区間で一致した。v0 は余り 2 の 60 フレーム、v1 は余り 2 の 18 フレーム、v3 は余り 3 の 60 フレーム、v4 は余り 4 の 18 フレーム、2:2 の v2 と v5 は 0 フレーム。
- 区間の境目の `sad_frame` は、511 と 812 が約 96 で、全体の中央値 (約 2.2) の 40 倍を超え、SC になっている。300、391、902 は約 2.3〜2.4 で、SC に見えない。平均輝度の変化は、全境目で 0.1 未満だった。
- 縞量は、3:2 の区間の I フレームで `comb_c_mean` が 0.09〜0.10 前後、P フレームで 0.03〜0.04 前後だった。2:2 の区間では `comb_c_mean` が約 0.04、`comb_p_mean` が約 0.09 で、c の方が小さい。

### 限界

- `hue` だけを変える境目 (300、391、902) は、色差が変わるだけで輝度は連続である。`ivtc-core` の特徴量は輝度だけを見るため、これらの境目は SC に見えない。SC あり / なしと位相ずれあり / なしの組み合わせのうち、「位相ずれあり、SC なし」と「位相が同じで SC あり」がない。
- `testsrc2` は動く部分が小さく、縞量が小さい (`docs/op-ed-feature-analysis.md` ほかの実動画より弱い) [仮説]。判定の余裕を試すには、全高の動くバーなどを重ねた版が必要になる。
- 静止区間がない。「SC 後に静止が続く」(`WORKLOG.md` の課題) は試せない。
- 拡張子は `.m2ts` だが、`-f mpegts` が作るのは 188 バイトの素の TS で、BDAV の 192 バイトではない。`-mpegts_m2ts_mode 1` で本物の M2TS にできる [未確認: 当該オプションで作った映像での挙動]。
- `docs/data/mixed-cadence.csv` は、サンドボックスの ffmpeg 6.1.1 (Ubuntu 24.04) で作った映像の解析結果である。ユーザーの環境で作った映像と、エンコーダの版が違えばビットは一致しない [未確認]。

### 再現方法

- CSV の一致の確認: `cd docs/data && sha256sum -c SHA256SUMS`。
- 実行: `python3 scripts/analyze_mixed_cadence.py docs/data/mixed-cadence.csv` (Python 3.10 以上、標準ライブラリのみ。`scripts/analyze_still_scene.py` の `load` を使う)。
- 出力の見出しと、本ドキュメントの数値の対応: `[データ]` は総フレーム数、`[結果1]` は `sad_fs` が小さい余り、`[結果2]` は境目の `sad_frame`、`[結果3]` は縞量。予測と一致した項目には `OK`、しなかった項目には `NG` が付く。
