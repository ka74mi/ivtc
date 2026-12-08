# 固定位相の間引き試作

入力 5 枚に 1 枚を固定の位相で落とし、出力タイムスタンプの方式と出力メディアタイプの宣言を MPC-HC の実機で比べるための試作の仕様と検証手順。IVTC の判定は含まない。位相の推定や weave は未実装で、位相は利用者が環境変数で与える。

記法: [確定] はテストまたは出典で確認済み、[報告] はユーザーの実機での報告、[仮説] は未検証の推測、[未確認] は未調査事項。

## 設定

環境変数は DMO の生成時に読む。MPC-HC は、環境変数を設定したシェルから起動する。

| 環境変数 | 値 | 既定 |
| --- | --- | --- |
| `PLAYBACK_IVTC_DECIMATE` | `0` から `4` | 未設定。未設定、空、範囲外、数値以外のときは間引かない (パススルー) |
| `PLAYBACK_IVTC_TIMESTAMPS` | `keep` または `regrid` | `regrid`。`DECIMATE` が有効なときだけ参照する |
| `PLAYBACK_IVTC_DELAY` | 遅延フレーム数 | `0` |

## 動作

実装は `crates/ivtc-core/src/decimate.rs` と `crates/ivtc-core/src/passthrough.rs`。

- [確定] 間引きは遅延キューの出口で行う。位相 `p` は、最初のフレーム (または不連続フラグのついたフレーム) を 0 とした入力フレーム列の位置で、5 枚周期の `p` 番目を落とす。
- [確定] flush、入力の画面サイズの変更、入力型の解除、不連続フラグのついたフレームで周期を 0 に戻す。
- [確定] 落としたフレームに不連続フラグがあれば、次に出力するフレームへ引き継ぐ。
- [確定] 落とすフレームは、入力の直後に `ProcessInput` が `S_FALSE` (出力なし) を返し、`ProcessOutput` も `S_FALSE` になる。`INCOMPLETE` フラグは、続けて出力できるフレームがあるときだけ立つ。
- [確定] `PLAYBACK_IVTC_DECIMATE` が無効なときの動作は、間引き導入前と同じ (出力時刻も入力のまま)。

## 出力タイムスタンプの方式

| 方式 | 出力の開始時刻 | 出力の長さ |
| --- | --- | --- |
| `keep` | 入力の時刻のまま | 入力の長さのまま |
| `regrid` | 最初に出力するフレームの入力時刻を起点に、`k` 枚目を `起点 + k × 1001 / 24000 秒` (100ns 単位に切り捨て) | 次のフレームの開始時刻との差 |

`regrid` の補足:

- [確定] 入力時刻がないフレームは、時刻も長さも付けずに出す。
- [確定] 入力時刻が格子から入力 2 フレーム分 (667334) より離れたとき、起点を入力時刻に取り直す。取り直しの回数は `flush` のトレースに `resyncs=` として出る。
- [確定] 入力が 30000/1001 で等間隔なら、どの位相・どの開始位置でも、3000 フレーム (約 100 秒) の間、取り直しは起きない。出力の開始時刻と入力時刻の差は、入力 1 フレーム分 (333667) に 2 (100ns) を足した値以内だった (`decimate::tests::regrid_stays_close_to_the_input_without_resync_for_every_phase_and_start`)。5 枚で入力が `5 × 1001 / 30000` 秒、4 枚で出力が `4 × 1001 / 24000` 秒となり、同じ長さになるため、時間がたってもずれは累積しない。
- [報告] 試験素材 1 本の `regrid` 5 通りの再生で、`resyncs=` は 0 のままだった。実際の M2TS のタイムスタンプでも、この素材では取り直しは起きなかった。他の素材は未確認。

## 出力メディアタイプ

間引きが有効なときだけ、`GetOutputType` が入力型を次のように書き換えた型を返す。下流が `SetOutputType` で別の型を指定した場合は、画素の配置が入力と同じであれば、そちらを採用する (従来どおり)。

- `VIDEOINFOHEADER2`: `dwInterlaceFlags` を 0 にし、`AvgTimePerFrame` を 417083 にする。
- `VIDEOINFOHEADER`: `AvgTimePerFrame` だけを 417083 にする。
- その他のフィールドは入力のままにする。

出典と確認状況:

- `dwInterlaceFlags` の `AMINTERLACE_IsInterlaced` が立っていなければプログレッシブで、他のビットは意味を持たない。Microsoft Learn「VIDEOINFOHEADER2 Structure」(`https://learn.microsoft.com/previous-versions//ms787914(v=vs.85)`、DirectShow 9.0 の旧版ドキュメント、2026-12-07 に確認)。
- フラグの値は、mingw-w64 の `dvdmedia.h` (`https://android.googlesource.com/toolchain/mingw/+/660e30709964dd21b06241ab1ddf0a60d780c613/mingw-w64-v5.0.0/mingw-w64-headers/direct-x/include/dvdmedia.h`、2026-12-07 に確認) による。`AMINTERLACE_IsInterlaced` は `0x1`、`AMINTERLACE_Field1First` は `0x4`。
- [確定] `AvgTimePerFrame` の 417083 は、`10000000 × 1001 / 24000` の小数点以下を切り捨てた値。
- [確定] 書き換えの結果は、`video_info::tests` と、`ivtc-dmo` の契約テスト (`decimating_dmo_offers_a_progressive_output_type_at_24000_1001`) が期待する。ただし契約テストは Linux では実行できず、Windows で未実行 [未確認]。
- [報告] DMO Wrapper と EVR は、書き換えた出力型を受け入れた (`GetOutputType` から `SetOutputType` の間にエラーはなかった。詳細は「検証結果」)。
- [未確認] EVR が出力をプログレッシブとして扱ったか。確認したのは、統計表示のフレームレートが約 23.976 になったことだけ。

## フィールド順

- [確定] 入力のフィールド順は、`VIDEOINFOHEADER2` の `dwInterlaceFlags` から `VideoInfo::field1_first()` で得る。`AMINTERLACE_IsInterlaced` が立っていなければ `None`、立っていれば `AMINTERLACE_Field1First` の有無を `Some(true)` または `Some(false)` で返す。`VIDEOINFOHEADER` では常に `None`。入力型を設定するたびに、トレースへ `interlace=` と `field1First=` が出る。
- [未確認] `AMINTERLACE_Field1First` を上位フィールド先 (TFF) と読み替えてよいか。上の Microsoft Learn には、先頭フィールドは PAL ではフィールド 1、NTSC ではフィールド 2 とあり、フラグだけでは上下が決まらない。LAV Video が実際にどう設定するかも、この試作では確かめていない。
- [報告] 試験素材の `SetInputType` は、全試験で `interlace=0x81 field1First=Some(false)` だった。`0x81` は `AMINTERLACE_IsInterlaced` (`0x1`) と `AMINTERLACE_DisplayModeBobOrWeave` (`0x80`) の組で、`AMINTERLACE_Field1First` は立っていない。上の Microsoft Learn の記述に従えば、フィールド 2 先は NTSC では上位フィールド先と読める [仮説]。他の素材では未確認。
- 間引きはフィールド順を使わない。IVTC 本体でも、weave の向きは `c` と `p` の縞量の相対比較で決める方針で、フィールド順を前提にしない (`docs/ivtc-design-options.md`)。

## 検証方法

### 前提条件

- Windows 実機で、管理者権限の PowerShell を使える。
- このブランチを取り込んだ最新のリポジトリで、`cargo xtask check` が通る。契約テスト 4 本の追加分もここで初めて実行される。
- 位相が一定の区間を含む、3:2 プルダウンの本編 M2TS (数分)。シークせず、先頭から通して再生する (シークで周期が 0 に戻り、位相の意味が変わるため)。
- MPC-HC の外部フィルターに `PlaybackIVTC DMO` を追加し、優先して使う設定にしてある (MPC-HC が DMO を外部フィルターとして扱う点は `docs/mpc-hc-dmo-notes.md`。メニューの名称は MPC-HC の版で異なる)。

### 手順

1. `cargo xtask reinstall` で DMO を登録し直す。
2. `cargo xtask trace-on` でトレースを有効にする。
3. 1 回の試験ごとに、`%PUBLIC%\PlaybackIVTC\trace.log` を削除する。
4. 環境変数を設定した同じ PowerShell から MPC-HC を起動して再生する。

    ```powershell
    $env:PLAYBACK_IVTC_DECIMATE = "0"
    $env:PLAYBACK_IVTC_TIMESTAMPS = "regrid"
    & "<mpc-hc の実行ファイル>" "<素材.m2ts>"
    ```

5. `PLAYBACK_IVTC_DECIMATE` を `0` から `4`、`PLAYBACK_IVTC_TIMESTAMPS` を `keep` と `regrid` に変えて、10 通りを試す。
6. 比較の基準として、環境変数を設定しない (パススルー) 場合も 1 回再生する。

### 確認ポイントと期待する結果

- [仮説] 位相が合った組み合わせ (5 通りのうち 1 つのはず) だけ、動きが 24p のように等間隔になる。残り 4 通りは、重複していない絵を落とすため、動きがぎくしゃくする。
- `regrid` では、動きが滑らかに見える。`keep` では 4 枚ごとに長い間が空いて見えることが予想される [仮説]。
- A/V 同期は、再生の最初と数分後の口の動きと音のずれで、方式ごとに比べる。`regrid` と `keep` のどちらでも、ずれが大きくなっていかないことが期待される [仮説]。
- トレースの `> ProcessOutput` に続く `out status=... time=...` の時刻で、出力が `regrid` なら約 41.7 ms (417083 または 417084) 間隔、`keep` なら入力と同じ時刻になっていること。
- `flush` のトレースの `resyncs=` が 0 のままであること。増える場合は、入力時刻が 30000/1001 の等間隔から外れている。
- `trace.log` の `SetInputType` の行にある `interlace=` と `field1First=` の値 (実ストリームでの値の記録用)。
- MPC-HC の統計表示 (`Ctrl+J`) のフレームレートが、間引き有効時に約 23.976 になること。
- 間引き有効時に、`GetOutputType` から `SetOutputType` までの行でエラー (`DMO_E_TYPE_NOT_ACCEPTED` など) が出ていないこと。

## 検証結果

2026-12-08 時点のユーザー報告。素材は、ユーザーが選んだ 3:2 の本編 1 本 (数分、シークなしで先頭から再生)。放送局、番組、フレーム数などの素材の詳細は記録していない。`PLAYBACK_IVTC_DECIMATE` の 0 から 4 と `PLAYBACK_IVTC_TIMESTAMPS` の `keep`、`regrid` の 10 通りと、環境変数なしを、「検証方法」の手順で再生した。

| 項目 | 結果 |
| --- | --- |
| 動きの等間隔 | [報告] 等間隔に見えた組み合わせは、`keep` と `regrid` のどちらでも位相 4 の 1 通りだけだった。縞が目立ち、判別しにくかった |
| `keep` と `regrid` の滑らかさ | [報告] 違いを識別できなかった |
| A/V 同期 | [報告] どちらの方式でも、数分の再生で音のずれはなかった |
| 出力型 | [報告] `regrid` の位相 0 から 4 の全 5 通りで `417083` を観測した。`DMO_E_TYPE_NOT_ACCEPTED` などのエラーは、環境変数なしを含む全試験で出なかった。統計表示 (`Ctrl+J`) のフレームレートは、間引きありで約 23.976、環境変数なしで 29.97 だった |
| 取り直し | [報告] 環境変数なしを含む全試験で `resyncs=0` のままだった |
| 入力型 | [報告] 全試験で `interlace=0x81 field1First=Some(false)` だった |

解釈と限界:

- 合う位相が `keep` と `regrid` で同じ (位相 4) だったことは、位相が間引きの位置だけで決まり、タイムスタンプの方式に依存しない動作と一致する。
- 出力時刻は、トレースの上では 2 方式で設計どおりに異なっていた (下の「出力時刻のトレース」)。それでも目視では違いを識別できなかった。[未確認] その理由。縞が目立ったこと、EVR が提示の時刻を調整したこと、違いが小さいことのどれが効いたかは分からない。
- [未確認] 滑らかさは目視だけで、EVR の統計などによる定量的な比較はない。
- [未確認] 素材は 1 本で、位相が一定の区間だけ。CM、位相のずれ、シーク後の再生は試していない。
- [未確認] `ivtc-dmo` の契約テスト (`cargo xtask check`) の実行結果の報告はない。DMO のビルドと再生は Windows 実機で動作した。
- サンドボックス (Linux) で確認できるのは `ivtc-core` のテスト (`cargo test -p ivtc-core`) だけで、`ivtc-dmo` は `windows` クレートを最小のスタブにした型検査までだった。

### 出力時刻のトレース

位相 4 の `keep` と `regrid` について、ユーザーが `trace.log` から抜粋した、入力 5 枚 (出力 4 枚) の 1 周期ぶん。2 つの試験は別のプロセスで、入力時刻は同じだった。時刻の単位は 100ns。

| 入力時刻 | `regrid` の出力時刻 | `keep` の出力時刻 |
| --- | --- | --- |
| 4802000 | 4885416 | 4802000 |
| 5135667 | 5302499 | 5135667 |
| 5469333 | 5719583 | 5469333 |
| 5803000 | なし (落とす) | なし (落とす) |
| 6136667 | 6136666 | 6136667 |

直前の出力は、どちらも 4468333 だった。

- [報告] `regrid` の出力時刻の間隔は、4468333 から順に 417083、417083、417084、417083 で、24000/1001 の格子に乗っている。入力時刻との差は +83416、+166832、+250250 と開いたあと、周期の最後の 5 枚目で -1 に戻り、累積しない。
- [報告] `keep` の出力時刻は入力と同じで、間隔は 333667、333666 のあと、落としたフレームをまたぐ 667334 (入力 2 フレーム分) になる。
- [報告] 落とすフレームでは、`ProcessInput` と、その直後の `ProcessOutput` の両方が `0x00000001` (`S_FALSE`) を返し、出力のあるフレームでは `ProcessOutput` が `0x00000000` を返して、`status=0x7` (同期点、時刻、長さ) だった。抜粋では、`ProcessInput` が 3 枚続けて `0x00000000` を返したあと、4 枚目だけ `0x00000001` で、5 枚目は `0x00000000` に戻っている。
- [未確認] 1 周期ぶんだけの抜粋で、全周期の確認ではない。出力の長さの値はトレースに出ない。
