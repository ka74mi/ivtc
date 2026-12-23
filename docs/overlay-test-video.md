## overlay-test-video

`scripts/make_overlay_video.py` は、24000/1001 fps の映像を 3:2 テレシネし、30i のテロップ (下部) とロゴ (左上) をフィールドごとに動かして合成した MPEG-2 TS を作る。テロップとロゴの除外 (`docs/ivtc-design-options.md`) を確認する。生成した映像はコミットしない。

## 使い方

Python 3 と、`drawtext` フィルタを含む ffmpeg が必要である。フォントは既定で `C:/Windows/Fonts/arial.ttf` を使う (`--font` で変更できる)。

```powershell
python scripts\make_overlay_video.py source_23976.mp4 overlay.ts --width 1920
```

- テロップは 40 秒周期の最初の 20 秒、ロゴは 30 秒周期の最初の 10 秒に表示する。
- `--no-telop`、`--no-logo` で合成を省く。比較の基準には両方を付ける。
- 幅は 1920 か 1440。ロゴの除外は 1920 の素材だけに効くため、1440 ではロゴが除外されない。

## 確認の手順

`ivtc-cli run` を `--zones on` と `off` で実行し、それぞれ `ivtc-cli score` (`docs/ivtc-cli-score.md`) で採点する。合成は下の絵の 3:2 の並びを変えないため、正解には入力の映像を使う。

採点するのは下の絵の組み合わせと枚数だけで、合成した文字の縞や残像は数えない。見た目は実機か出力映像で確認する。

## 確認済みの結果

ffmpeg の `testsrc2` (1920x1080、44 秒) に合成した映像では、除外ありは `combed=0`、`excess=0`、除外なしは `combed=0`、`excess=118` だった。`testsrc2` は合成しなくても除外が働くため、除外の開始と終了の確認には実写に近い素材を使う。
