# WORKLOG

最終更新: 2026-12-11、記法: [確定] はログ・ソース・テストで確認済み、[報告] はユーザー報告、[仮説] は未検証の推測、[未確認] は未調査事項、[決定] はユーザーと合意した設計の結論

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
  - `PLAYBACK_IVTC_DELAY`: 遅延パススルーの遅延フレーム数 (既定値 `0`)。
  - `PLAYBACK_IVTC_DECIMATE` (`0` から `4`、未設定なら間引かない)、`PLAYBACK_IVTC_TIMESTAMPS` (`keep` または `regrid`、既定 `regrid`): 間引き試作の設定。仕様は `docs/fixed-phase-decimation.md`。
  - `PLAYBACK_IVTC_TRACE`: トレースの出力先。未設定なら HKLM `SOFTWARE\PlaybackIVTC` の `Trace` を参照する。既定の出力先は `%PUBLIC%\PlaybackIVTC\trace.log`。ログは追記されるため、測定前に毎回削除する。

## 3. 現在進行中の作業

- 目的: IVTC ロジックの設計を、実動画と疑似データの解析結果を踏まえて確定する。[報告] 2026-12-08 から、ユーザーの指示で未決事項を 1 つずつ進めている。
- 資料: 設計の候補と決定事項は `docs/ivtc-design-options.md`。評価器の仕様と、試作映像 v2・v3 の合格基準は `docs/synthetic-evaluation.md`。解析結果の資料は「5. 参考資料」。
- 進捗:
  - [決定] 位相の予測の使い方 (予測を主とし、重複の証拠で検証と修正をする併用)、出力タイムスタンプの方式 (付け直しを採用)、位相推定の形 (因果的な状態機械を基本にし、遅延窓の中で遡って適用する) は決定済み。位相の信頼度は初期値を試算済み (`docs/phase-confidence-analysis.md`)。縞のイベントのしきい値は、固定 0.6 では疑似データ v2 で成立せず、床との相対にする。
  - [決定] weave の選択は、位相に頼らず、c と p の縞量の相対比較で決める (max の差が同程度のときだけ mean で決め、同程度なら c)。余白は max が 0.15、mean が 0.10。手元の 10 データ (6964 フレーム) で、縞が影響する選び間違いは 0。実装前で、`ivtc-core` での採点は [未確認] (`docs/weave-selection-analysis.md`)。
  - [確定] 位相は、同じ番組の中で、静止画や SC を挟んでも一定だった。位相が絞れるまでの目安は、横スクロールで SC から 3〜5 フレーム、静止からのゆっくりスクロールで 3 フレーム、口パクで 13〜26 フレーム。
  - [確定] 誤りと 2:2 でのロックが残るのは、SC として検出できない境界の周辺 (v2 の 5 境界) で、3 つの対策では解消しなかった。
  - [確定] 固定位相の間引き (`keep`、`regrid`) を `ivtc-core` に試作し、`cargo test` で確認した。[報告] Windows 実機の MPC-HC で、3:2 の本編 1 本を 10 通り (位相 0 から 4、2 方式) 再生し、等間隔に見えたのは位相 4 だけだった (方式によらず)。A/V 同期のずれ、出力型の拒否、タイムスタンプの取り直しはなかった。`keep` と `regrid` の滑らかさの違いは目視で識別できなかった。
- 未解決事項:
  - 位相の推定:
    - [確定] CM 枠の前後で、同じ番組の位相が 1 つずれた (1 例のみ)。[未確認] 他の番組、他の CM 枠でも違うのか。違う理由も [未確認]。
    - [決定] 位相の推定が必要なのは間引きだけ (weave の向きは位相に頼らず決める)。
    - [確定] max_block の事象を位相推定の第 1 の手がかりにする方式は、30i のテロップ中は使えない。`comb_c_mean - comb_p_mean` と `sad_fs` の最小位置を手がかりにする方式の検討が要る。
    - [確定] 口の開閉の周期が 4 コマ (3:2 の 1 サイクルと同じ) だと、縞が位相 2 のフレームだけに出て、位相が 2 つの候補から絞れない。[未確認] 実アニメで、この周期が続くことがあるか。続く場合に、重複の証拠など別の手がかりで位相を決められるか。
  - 実装:
    - [決定] 出力タイムスタンプは付け直しを採用し、落とさない区間は入力時刻のままにする。定義の実装は未着手で、`decimate.rs` の `regrid` は試作のまま。[未確認] 決めた定義での、実機の A/V 同期。
    - [報告] 試験素材の入力型は `interlace=0x81 field1First=Some(false)` だった。[未確認] `AMINTERLACE_Field1First` を上位フィールド先 (TFF) と読み替えてよいか。NTSC の上位フィールドはフィールド 2 という記述からは、フィールド 2 先は上位先と読める [仮説]。weave の向きは縞量の相対比較で決める方針のため、読み替えが必要かも未定 (`docs/fixed-phase-decimation.md`)。
    - [未確認] 契約テストの実行結果 (`docs/fixed-phase-decimation.md`)。
  - 検証素材の不足:
    - [報告] 実動画のサンプルが少ない。OP / ED の入りでケイデンスが変わるソースは稀。
    - [未確認] ゆっくり動く他のシーン (遠景のパン、ズームなど) で、位相が数フレームで絞れるか。解析した実動画は、静止からのゆっくりスクロール 1 本だけ。
    - [未確認] 他のテロップ (高さ、速さ、半透明、画面上部、24p) で、同じ結果になるか。d のしきい値 (0.01〜0.02) が、`--coring` の変更や他の本編でも通用するか。
    - [未確認] 評価器の正解 (`FrameTruth`) で、「領域の一部が常に縞になる」30i のテロップをどう表すか。
    - [未確認] 2:2 の静止区間、実アニメの絵柄・ノイズ・フェードを含む映像は、試作映像 v2 にも v3 にもない。
    - [未確認] 民放連技術規準 T031 と T035 に、映像の cadence の記載があるか (`docs/ivtc-design-options.md` の前提)。

## 4. 次のステップ

1. 実動画の解析結果から設計を確定し、結論を `docs/ivtc-design-options.md` の「決定事項」に書く。残る未決事項は次の 3 つで、より多くの実動画の解析結果を見てから、ユーザーの指示で 1 つずつ決める。完了の判断基準は、これらに結論が出ていること。
   - 位相の信頼度の残り: SC として検出できない境界での変化点の位置の求め方 (2:2 の判定と合わせて決める)、位相を捨てる条件、予測と重複の証拠が食い違うときに証拠に従う強さの判定、位相を遡って確定する具体的な方法。
   - 間引きの上限の置き方 (D のために 1 周期で 2 枚を落とす条件を含む)。
   - 2:2 の判定の形 (c と p の相対比較の余白、`xo` が出ない長さ、動きが小さい区間での扱い)。
2. 確定した設計で `ivtc-core` に IVTC (位相推定・weave の選択・間引き) を実装し、疑似データと試作映像 v2 で採点する。

## 5. 参考資料

作業内容に応じて必要なものだけ参照する。

- 設計と調査:
  - `docs/ivtc-design-options.md`: 設計候補の比較と決定事項。
  - `docs/prior-art-survey.md`: 論文、特許、TIVTC の調査結果と、別系統レポートとの照合。
  - `docs/weave-selection-analysis.md`: weave の候補 (c または p) を縞量の相対比較で選ぶ規則の比較。再現は `scripts/analyze_weave_selection.py`。
  - `docs/phase-confidence-analysis.md`: 位相の推定器の信頼度 (縞のイベントのしきい値、スコアとロックの条件、SC の扱い、遡りの窓) の試算。再現は `scripts/analyze_phase_confidence.py`。
  - `docs/fixed-phase-decimation.md`: 固定位相の間引き試作の仕様 (環境変数、出力タイムスタンプの方式、出力メディアタイプ、フィールド順) と、実機での検証手順と結果。
  - `docs/vapoursynth-ivtc-reference.md`: VapourSynth 版の実装詳細・アルゴリズム・既知の整理ポイント。
  - `docs/mpc-hc-dmo-notes.md`: MPC-HC・DMO Wrapper・DirectShow に関する技術的な知見。
  - `docs/scene-change-cadence-instability.md`: シーンチェンジ前後のケイデンス不安定に関する観測結果。
- 実動画の解析 (CSV は `docs/data/`):
  - `docs/ivtc-cli-dump.md`: `ivtc-cli dump` の使い方と CSV の列の定義。
  - `docs/op-ed-feature-analysis.md`: OP / ED の解析結果と、設計への示唆。
  - `docs/program-cm-feature-analysis.md`: 本編と CM 境界の解析結果と、madVR の観察。
  - `docs/still-scene-and-cm-boundary-analysis.md`: 静止画・口パク・スクロールを含む区間と、本編 (3:2) と CM (2:2) の境界の解析結果。
  - `docs/cm-break-phase-analysis.md`: 本編 → CM 7 本 → 本編を 1 本で通した解析結果 (CM 枠の前後の位相)。
  - `docs/slow-scroll-analysis.md`: 本編の「静止の後、ゆっくりスクロール」の解析結果 (動き出しから位相が絞れるまで、床、GOP)。再現は `scripts/analyze_yukkuri.py`。
  - `docs/telop-analysis.md`: CM 明けの 30i のテロップが、縞の事象と位相の推定に与える影響。再現は `scripts/analyze_telop.py`。
  - 上記のうち 5 つの解析結果の再現: `scripts/analyze_cadence.py`、`scripts/analyze_still_scene.py`、`scripts/analyze_op_ed.py`、`scripts/analyze_cm_break.py`、`scripts/analyze_mixed_cadence.py`。
- 疑似データと試作映像:
  - `docs/synthetic-evaluation.md`: 疑似データ生成器と評価器の仕様、評価指標の定義、合格基準、限界。
  - `docs/mixed-cadence-test-video.md`: 3:2 と 2:2 を混在させた試作映像の作り方、正解表、確認結果と限界。
  - `docs/mixed-cadence-test-video-v2.md`: スクリプト版 (v2) の仕様、正解表、確認結果、ffmpeg の版による差、限界。作成は `scripts/make_test_video.py`、照合は `scripts/analyze_test_video.py` (正解表は `make_test_video.py` の `plan()`)。
  - `docs/mouth-test-video-v3.md`: 口パク相当の試作映像 (v3) の仕様、正解表、縞が口の位置だけに出ていることの検証、実動画との比較、限界。作成は `scripts/make_mouth_video.py`、縞の位置と数の照合は `scripts/verify_mouth_video.py`、`docs/data/test_mouth_v3.csv` の集計は `scripts/analyze_mouth_video.py` (正解表は `make_mouth_video.py` の `plan()`)。
