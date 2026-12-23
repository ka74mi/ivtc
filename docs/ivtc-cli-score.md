## ivtc-cli-score

`ivtc-cli score` は、3:2 テレシネ前の 24p 映像を正解として、`ivtc-cli run` のトレースを採点する。試験映像の作り方を知っていることが前提で、放送の録画は採点できない。

## 対象の映像

24000/1001 fps の映像を、次のフィルタで 30000/1001 fps の TFF にテレシネしたものを `run` に入力する。`-ss` などで先頭を切ると対応がずれる。

```
telecine=first_field=top:pattern=23,setfield=tff
```

## 使い方

`score` には、テレシネ前の映像を、テレシネ後と同じサイズの gray の raw フレームで渡す。Windows では PowerShell 7.4 以上か `cmd` を使う。

```powershell
cmd /c "ffmpeg -i telecined.ts -an -fps_mode passthrough -pix_fmt nv12 -f rawvideo - | ivtc-cli.exe run --width 1440 --height 1080 --field-order tff --trace trace.log > NUL"
cmd /c "ffmpeg -i source_23976.mp4 -an -fps_mode passthrough -vf scale=1440:1080:flags=lanczos -pix_fmt gray -f rawvideo - | ivtc-cli.exe score --width 1440 --height 1080 --trace trace.log --list list.csv"
```

映像が要らないときは、上のように `cmd` で `NUL` へ捨てる。PowerShell の `> $null` は、処理が極端に遅くなる。

## 出力

| 項目 | 内容 |
| --- | --- |
| `combed` | 残したフレームのうち、2 つのフィールドが別の絵であるもの |
| `excess` | 正解より多く出力した枚数。位相が確定する前の区間も含む |
| `short` | 正解より少なく出力した枚数 |
| `lost` | 1 枚も出力しなかった絵の数。`short` に含まれる |

同じ絵が n フレーム続く区間は、n 枚の出力を正解とする。`--list` の `frame_first` と `frame_last` は、トレースの `#` の番号である。

## 同じ絵の判定

連続する元フレームを 16x16 のブロックごとに比べ、輝度の差の平均の最大値が `--same-threshold` (既定 8) 以下なら同じ絵とする。`difference` の行は、この値の分布である。

しきい値が低いと、圧縮ノイズで同じ絵が分かれる。高いと、小さな動きが同じ絵になり、縞や欠落を見逃す。素材ごとに分布を確認する。

## 限界

- テレシネ後に合成した 30i のテロップやロゴは、正解に含まれない。
- 出力の時刻は採点しない。
- 静止が長く続く区間の枚数の違いは、画面では見えないが数える。
