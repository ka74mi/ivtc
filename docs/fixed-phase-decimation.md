# 固定位相の間引き試作

入力 5 枚に 1 枚を固定の位相で落とし、出力タイムスタンプの方式と出力メディアタイプの宣言を MPC-HC の実機で比べるための試作の仕様と検証手順。IVTC の判定は含まない。位相の推定や weave は未実装で、位相は利用者が環境変数で与える。

記法: [確定] はテストまたは出典で確認済み、[未確認] は未検証。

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
- [未確認] 実際の M2TS のタイムスタンプ (PTS の揺れ、欠け) でも取り直しが起きないか。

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
- [未確認] DMO Wrapper と EVR が、入力と異なる `AvgTimePerFrame` と `dwInterlaceFlags` の出力型を受け入れ、EVR がプログレッシブとして表示するか。

## フィールド順

- [確定] 入力のフィールド順は、`VIDEOINFOHEADER2` の `dwInterlaceFlags` から `VideoInfo::field1_first()` で得る。`AMINTERLACE_IsInterlaced` が立っていなければ `None`、立っていれば `AMINTERLACE_Field1First` の有無を `Some(true)` または `Some(false)` で返す。`VIDEOINFOHEADER` では常に `None`。入力型を設定するたびに、トレースへ `interlace=` と `field1First=` が出る。
- [未確認] `AMINTERLACE_Field1First` を上位フィールド先 (TFF) と読み替えてよいか。上の Microsoft Learn には、先頭フィールドは PAL ではフィールド 1、NTSC ではフィールド 2 とあり、フラグだけでは上下が決まらない。LAV Video が実際にどう設定するかも、この試作では確かめていない。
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

### 再現できる範囲

サンドボックス (Linux) で確認したのは `ivtc-core` のテスト (`cargo test -p ivtc-core`) だけ。`ivtc-dmo` の変更 (環境変数の読み取り、出力型の書き換え、契約テスト) は、`windows` クレートを最小のスタブに置き換えた型検査を通しただけで、実際のビルドとテストは Windows で未確認。再生結果、A/V 同期、EVR での表示も未確認。
