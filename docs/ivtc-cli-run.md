## ivtc-cli-run

`ivtc-cli run` は、NV12 の raw フレームを DMO と同じ `ivtc_core::ivtc::Ivtc` で処理し、IVTC 後の NV12 を出力する。テロップとロゴの領域の除外を含む判定を、MPC-HC を使わずに再現できる。

## 使い方

バイナリをパイプで渡すため、Windows では PowerShell 7.4 以上か `cmd` を使う。Windows PowerShell 5.1 はパイプのバイト列を変換する。

```powershell
ffmpeg -i .\in.ts -an -fps_mode passthrough -pix_fmt nv12 -f rawvideo - | .\ivtc-cli run --width 1440 --height 1080 --field-order tff --trace trace.log --times times.csv > out.nv12
```

- 標準出力は、幅 x 高さの NV12 の raw フレームを出力順に並べたものである。デバッグ表示は描かない。1440x1080 では 1 フレームが約 2.3 MB になる。
- `--trace` は判定のトレースを書き出す。項目は `docs/ivtc-device-check.md` の「表示の内容」を参照する。
- `--zones off` は、テロップとロゴの領域を判定から除外しない。除外の影響を調べるためのもので、既定は `on` である。
- `--times` は出力フレームごとの時刻と長さを 100 ns 単位の CSV で書き出す。raw の映像には時刻が含まれない。

## 限界

- 入力の時刻は使わず、30000/1001 fps の連続した入力とみなす。不連続 (シーク、ドロップ) は再現しない。
- デコードは ffmpeg が行うため、LAV Video とのフレーム数やフィールド順の違いは確認できない。
