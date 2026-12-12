# WORKLOG

最終更新: 2026-12-12

凡例:

- [確定]: ログ・ソース・テストで確認済み。
- [報告]: ユーザー報告。
- [仮説]: 未検証の推測。
- [未確認]: 未調査事項。
- [決定]: ユーザーと合意した設計の結論。

用語:

- c、p: weave の候補。現フレームの先フィールドに、c は現フレーム、p は前フレームの後フィールドを組み合わせる。
- 縞のイベント: c と p の縞量の max のうち、一方だけがしきい値を超えたフレーム。
- 重複の証拠: 同じ内容のフィールドまたはフレームが連続していることを示す SAD の値。
- SC: シーンチェンジ。
- D: 直前のフレームの完全な複製。
- `xo`: c には縞があり、p には縞がないフレーム。

## 1. 目的と方針

- 既存の VapourSynth C++ 版 IVTC (日本の地上波アニメ向け、24p 間引き + Weave) を、VapourSynth 非依存の Rust 製 DirectShow DMO として作り直す。
- 開発方針: 先にパススルー DMO を完成させて実機で確認する。その後、解析・ケイデンス検出・Weave を `ivtc-core` へ段階的に移植する。縞検出ロジックは差し替え可能な構造にする。

## 2. 構成 (ワークスペース)

- `crates/ivtc-core`: 純 Rust、DirectShow 非依存のコア ライブラリ。
  - `nv12`、`video_info`: フレームと映像情報。
  - `delay_queue`、`passthrough`: 遅延パススルー。
  - `decimate`: 固定位相の間引きと、出力タイムスタンプの方式 (試作)。
  - `features`: 縞量と差分の特徴量。
  - `synth`、`eval`、`decision`: 3:2・2:2 の疑似データ生成器、判定結果の評価器、判定結果の型と何もしないベースライン。
  - `features_csv`: `ivtc-cli dump` の CSV の読み込み。
- `crates/ivtc-dmo` (cdylib): DMO 本体。COM の手書き実装、レジストリ登録 (`VIDEO_EFFECT`、NV12 入出力)、トレース機能を含む。
- `crates/ivtc-cli`: 解析用 CLI。`dump` が NV12 の raw を標準入力から読み、フレームごとの特徴量を CSV で出力する。IVTC の判定は含まない。仕様は `docs/ivtc-cli-dump.md`。
- `crates/xtask`: ビルド・登録・トレース制御のタスク ランナー。サブコマンドは `build`、`register`、`unregister`、`reinstall`、`check`、`trace-on [path|debug]`、`trace-off`。
- 実機で使う環境変数:

| 環境変数 | 内容 | 値 | 未設定の場合 |
| --- | --- | --- | --- |
| `PLAYBACK_IVTC_DELAY` | 遅延パススルーの遅延フレーム数 | フレーム数 | `0` |
| `PLAYBACK_IVTC_DECIMATE` | 間引き試作で落とす位相 | `0`〜`4` | 間引かない |
| `PLAYBACK_IVTC_TIMESTAMPS` | 間引き試作の出力タイムスタンプの方式 | `keep`、`regrid` | `regrid` |
| `PLAYBACK_IVTC_TRACE` | トレースの出力先 | ファイル パス、`debug` | レジストリの値を参照 |

  - 間引き試作の仕様は `docs/fixed-phase-decimation.md`。
  - `PLAYBACK_IVTC_TRACE` が未設定の場合は、HKLM `SOFTWARE\PlaybackIVTC` の `Trace` を参照する。
  - `cargo xtask trace-on` で出力先を省略すると、`%PUBLIC%\PlaybackIVTC\trace.log` が設定される。
  - ログは追記されるため、測定のたびに事前に削除する。

## 3. 現在進行中の作業

- 目的: 実動画と疑似データの解析結果に基づいて、IVTC ロジックの設計を確定する。
- 進め方: [報告] 2026-12-08 から、ユーザーの指示で未解決事項を 1 つずつ検討している。
- 資料:
  - 設計の候補と決定事項: `docs/ivtc-design-options.md`。
  - 評価器の仕様と、試作映像 v2・v3 の合格基準: `docs/synthetic-evaluation.md`。
  - 解析結果: 「5. 参考資料」。
- 進捗:
  - [決定] 間引きは、位相の予測を主とし、重複の証拠で予測を検証・修正する。
  - [決定] 出力タイムスタンプは、24000/1001 の間隔に付け直す。
  - [決定] 位相推定は、フレームを順に処理して状態を更新する因果的な状態機械を基本とする。確定した位相は、遅延キューに保持している出力前のフレームにも遡って適用する。
  - [決定] 縞のイベントのしきい値は、縞量の基準値に対する相対値とする。基準値は、直前のフレーム群の縞量の中央値から求める。固定値 0.6 では、疑似データ v2 の全フレームで c が縞ありと判定され、位相が一度も確定しなかった。
  - 位相の信頼度の初期値は試算済み (`docs/phase-confidence-analysis.md`)。
  - [決定] weave の候補は、位相を使わず、c と p の縞量の相対比較で選ぶ。
    - max の相対差で選ぶ。その絶対値が 0.15 以下の場合は、mean の相対差が +0.10 を超えれば p、それ以外は c を選ぶ。
    - 手元の 10 データ (6964 フレーム) では、縞の見え方に影響する誤選択は 0 件だった。
    - この規則は未実装で、`ivtc-core` に実装した場合の採点は [未確認] (`docs/weave-selection-analysis.md`)。
  - [確定] 同じ番組の位相は、静止画や SC を含む区間でも一定だった。ただし、CM 枠の前後で異なる例が 1 つある。
  - [確定] 位相の候補が 1 つに限定されるまでのフレーム数の目安は、次のとおり。
    - 横スクロール: SC から 3〜5 フレーム。
    - 静止からのゆっくりしたスクロール: 動き出しから 3 フレーム。
    - 口パク: 13〜26 フレーム。
  - [確定] 疑似データ v2 には、SC として検出できない境界が 5 か所ある。残る位相の誤りと、2:2 区間で 3:2 の位相が確定する現象は、この境界の周辺で発生する。比較した 3 つの対策では解消しなかった。
  - [確定] 固定位相の間引きを `ivtc-core` に試作し、`cargo test` で確認した。出力タイムスタンプの方式は `keep` と `regrid` の 2 つ。
  - [報告] Windows 実機の MPC-HC で、3:2 の本編 1 本を、位相 0〜4 と 2 方式の計 10 通りで再生した。
    - 動きが等間隔に見えたのは、どちらの方式でも位相 4 だけだった。
    - A/V 同期のずれ、出力型の拒否、タイムスタンプの起点の取り直しは発生しなかった。
    - `keep` と `regrid` の滑らかさの違いは、目視では識別できなかった。
- 未解決事項:
  - 位相の推定:
    - [確定] CM 枠の前後で、同じ番組の位相が 1 異なっていた (1 例のみ)。
    - [未確認] 他の番組や CM 枠でも位相が変わるか。位相が変わる原因。
    - [決定] 位相の推定を必要とするのは間引きだけで、weave の候補の選択には使わない。
    - [確定] c と p の max のうち一方だけがしきい値を超えることを根拠に位相を推定する方式は、30i のテロップの表示中は使えない。c と p の両方がしきい値を超え、縞のイベントが発生しなくなるためである。
    - [確定] 代わりの根拠として、`comb_c_mean - comb_p_mean` (以下 d) と、`sad_fs` が最小になる位置の検討が必要。
    - [確定] 口の開閉の周期が 4 コマの場合、縞は `FrameTruth.phase` が 2 のフレームだけに現れる。4 コマは 3:2 の 1 サイクル分の元フレーム数と同じである。このため、縞だけでは位相の候補が 2 つから 1 つに限定されない。
    - [未確認] 実際のアニメで、この周期が継続することがあるか。継続する場合に、重複の証拠などの別の根拠で位相を決定できるか。
  - 実装:
    - [決定] 出力タイムスタンプは、落とすフレームを区切りとする区間内で等分して付け直す。間引かない区間は入力時刻のままにする。
    - この定義は未実装。`decimate.rs` の `regrid` は、固定の間隔で時刻を割り当てる試作のままである。
    - [未確認] この定義を実装した場合の、実機での A/V 同期。
    - [報告] 試験用の映像の入力型は `interlace=0x81 field1First=Some(false)` だった。
    - [未確認] `AMINTERLACE_Field1First` を上位フィールド先 (TFF) と解釈してよいか。
    - [仮説] NTSC の上位フィールドはフィールド 2 であるという記述に基づくと、フィールド 2 先は上位フィールド先と解釈できる。
    - weave の候補は縞量の相対比較で選ぶため、この解釈が必要かどうかも未定 (`docs/fixed-phase-decimation.md`)。
    - [未確認] `ivtc-dmo` の契約テストの実行結果 (`docs/fixed-phase-decimation.md`)。
  - 検証データの不足:
    - [報告] 実動画のサンプルが少ない。OP / ED への切り替わりでケイデンスが変わる映像は稀である。
    - [未確認] 遠景のパンやズームなど、ゆっくり動く他のシーンでも、位相の候補が数フレームで 1 つに限定されるか。解析済みの実動画は、静止からのゆっくりしたスクロール 1 本だけである。
    - [未確認] 高さ、速さ、透過の有無、表示位置、24p などの条件が異なるテロップでも、同じ結果になるか。
    - [未確認] d のしきい値 (0.01〜0.02) が、`--coring` を変更した場合や他の本編でも有効か。
    - [未確認] 「領域の一部に常に縞がある」30i のテロップを、評価器の正解データ (`FrameTruth`) でどう表現するか。
    - [未確認] 試作映像 v2 と v3 には、2:2 の静止区間、実際のアニメの絵柄、ノイズ、フェードが含まれていない。
    - [未確認] 民放連技術規準 T031 と T035 に、映像の cadence の記載があるか (`docs/ivtc-design-options.md` の前提)。

## 4. 次のステップ

1. 実動画の解析結果から設計を確定し、結論を `docs/ivtc-design-options.md` の「決定事項」に記載する。
   - 進め方: 実動画の解析結果を増やしたうえで、ユーザーの指示に従い、次の 3 つを 1 つずつ決定する。
     - 位相の信頼度の残りの項目:
       - SC として検出できない境界で、位相の変化点を特定する方法。2:2 の判定と合わせて決める。
       - 位相を破棄する条件。
       - 予測と重複の証拠が一致しない場合に、どの程度明確な証拠があれば証拠を優先するか。
       - 位相を遡って確定する具体的な方法。
     - 間引き枚数の上限。D がある場合に 1 周期で 2 枚を間引く条件も含める。
     - 2:2 の判定方法。c と p の相対比較の判定マージン、`xo` が現れない区間の長さの基準、動きが小さい区間の扱いを含める。
   - 完了の判断基準: 上記 3 つの結論が出ていること。
2. 確定した設計に基づいて、`ivtc-core` に IVTC の位相推定、weave の候補の選択、間引きを実装し、疑似データと試作映像 v2 で採点する。

## 5. 参考資料

作業内容に応じて必要なものだけ参照する。

- 設計と調査:
  - `docs/ivtc-design-options.md`: 設計候補の比較と決定事項。
  - `docs/prior-art-survey.md`: 論文、特許、TIVTC の調査結果と、別系統レポートとの照合。
  - `docs/weave-selection-analysis.md`: weave の候補 (c または p) を縞量の相対比較で選ぶ規則の比較。再現は `scripts/analyze_weave_selection.py`。
  - `docs/phase-confidence-analysis.md`: 位相の推定器の信頼度の試算。対象は、縞のイベントのしきい値、スコアと位相の確定条件、SC の扱い、位相を遡って適用するフレーム数。再現は `scripts/analyze_phase_confidence.py`。
  - `docs/fixed-phase-decimation.md`: 固定位相の間引き試作の仕様 (環境変数、出力タイムスタンプの方式、出力メディアタイプ、フィールド順) と、実機での検証手順と結果。
  - `docs/vapoursynth-ivtc-reference.md`: VapourSynth 版の実装詳細、アルゴリズム、未使用コードや重複処理などの既知の課題。
  - `docs/mpc-hc-dmo-notes.md`: MPC-HC・DMO Wrapper・DirectShow に関する技術的な知見。
  - `docs/scene-change-cadence-instability.md`: シーンチェンジ前後のケイデンス不安定に関する観測結果。
- 実動画の解析。CSV は `docs/data/` にある。
  - `docs/ivtc-cli-dump.md`: `ivtc-cli dump` の使い方と CSV の列の定義。
  - `docs/op-ed-feature-analysis.md`: OP / ED の解析結果と、設計への示唆。
  - `docs/program-cm-feature-analysis.md`: 本編と CM 境界の解析結果と、madVR の観察。
  - `docs/still-scene-and-cm-boundary-analysis.md`: 静止画・口パク・スクロールを含む区間と、本編 (3:2) と CM (2:2) の境界の解析結果。
  - `docs/cm-break-phase-analysis.md`: 本編、CM 7 本、本編の順に連続する区間の解析結果。CM 枠の前後の位相を比較している。
  - `docs/slow-scroll-analysis.md`: 本編の「静止の後、ゆっくりスクロール」の解析結果。動き出しから位相の候補が 1 つに限定されるまでのフレーム数、縞量の基準値、GOP の影響を扱う。再現は `scripts/analyze_yukkuri.py`。
  - `docs/telop-analysis.md`: CM 明けの 30i のテロップが、縞のイベントと位相の推定に与える影響。再現は `scripts/analyze_telop.py`。
  - `program-cm`、`still-scene`、`op-ed`、`cm-break` の 4 つの解析結果の再現: `scripts/analyze_cadence.py`、`scripts/analyze_still_scene.py`、`scripts/analyze_op_ed.py`、`scripts/analyze_cm_break.py`。
- 疑似データと試作映像:
  - `docs/synthetic-evaluation.md`: 疑似データ生成器と評価器の仕様、評価指標の定義、合格基準、限界。
  - `docs/mixed-cadence-test-video.md`: 3:2 と 2:2 を混在させた試作映像の作成方法、正解表、確認結果、限界。照合は `scripts/analyze_mixed_cadence.py`。
  - `docs/mixed-cadence-test-video-v2.md`: スクリプト版 (v2) の仕様、正解表、確認結果、ffmpeg のバージョンによる差、限界。作成は `scripts/make_test_video.py`、照合は `scripts/analyze_test_video.py` (正解表は `make_test_video.py` の `plan()`)。
  - `docs/mouth-test-video-v3.md`: 口パクを模した試作映像 (v3) の仕様、正解表、縞が口の位置だけに現れることの検証、実動画との比較、限界。作成は `scripts/make_mouth_video.py`、縞の位置と数の照合は `scripts/verify_mouth_video.py`、`docs/data/test_mouth_v3.csv` の集計は `scripts/analyze_mouth_video.py` (正解表は `make_mouth_video.py` の `plan()`)。
