# WORKLOG

最終更新: 2026-12-08、記法: [確定] はログ・ソース・テストで確認済み、[報告] はユーザー報告、[仮説] は未検証の推測、[未確認] は未調査事項、[決定] はユーザーと合意した設計の結論

## 1. 目的と方針
- 既存の VapourSynth C++ 版 IVTC (日本の地上波アニメ向け、24p 間引き + Weave) を、VapourSynth 非依存の Rust 製 DirectShow DMO として作り直す。再生プレイヤーは MPC-HC とする。
- 開発方針: 先にパススルー DMO を完成させて実機で確認する。その後、解析・ケイデンス検出・Weave を `ivtc-core` へ段階的に移植する。縞検出ロジックは差し替え可能な構造にする。
- 対象フォーマット: M2TS (地上波) の NV12・8 bit のみ。10 bit 対応は不要 (本人見込み)。

## 2. 環境
- 実行環境: Windows、sudo が利用できる PowerShell。Rust は stable 1.100.0 (x86_64-pc-windows-msvc)。
- 開発ディレクトリ: `C:\Users\ka74mi\workspace\ivtc`
- ビルド・テスト制約: Linux上の作業サンドボックスで `cargo check`、`cargo clippy`、`cargo test`、`cargo fmt` を実行できるのは `ivtc-core`、`ivtc-cli`、`xtask` のみ。`ivtc-dmo` は windows-core がLinuxでコンパイルできないため、ビルドもテストもWindows環境(実機またはWindowsのCI)でのみ確認できる。**Windows実機での動作確認はすべてユーザー環境に依存する。**
- 最新の修正版は `https://github.com/ka74mi/ivtc` を clone して取得する。

## 3. 構成 (ワークスペース)
- `crates/ivtc-core`: 純 Rust、DirectShow 非依存のコア ライブラリ。`nv12`、`video_info`、`delay_queue`、`passthrough`、`decimate` (固定位相の間引きと出力タイムスタンプの方式)、`features` (縞量と差分の特徴量)、`synth` (3:2・2:2 の疑似データ生成器)、`eval` (判定結果の評価器)、`decision` (判定結果の型と何もしないベースライン)、`features_csv` (ivtc-cli dump の CSV の読み込み) を実装済み。
- `crates/ivtc-dmo` (cdylib): COM の手書き実装 (`IMediaObject`)、レジストリ登録 (`DMORegister`、`VIDEO_EFFECT` カテゴリ、NV12 入出力)、トレース機能を含む DMO 本体。CLSID は `{D4B4B989-6B2A-4D0C-8C47-5D3F5CA5A7A1}`。
- `crates/ivtc-cli`: 解析用 CLI。`dump` サブコマンドが NV12 の raw を標準入力から読み、フレームごとの特徴量を CSV で出力する。仕様は `docs/ivtc-cli-dump.md`。IVTC の判定は含まない。
- `crates/xtask`: ビルド・登録・トレース制御用のタスク ランナー。サブコマンドは `build`、`register`、`unregister`、`reinstall`、`check`、`trace-on [path|debug]`、`trace-off`。
- クレートとエディション: `windows` および `windows-core` は `=0.62.2` に固定し、Rust edition 2024 を使用。
- 遅延パススルー設定: 環境変数 `PLAYBACK_IVTC_DELAY` (既定値 `0`) で遅延フレーム数を指定可能。
- 間引き試作の設定: 環境変数 `PLAYBACK_IVTC_DECIMATE` (`0` から `4`、未設定なら間引かない) と `PLAYBACK_IVTC_TIMESTAMPS` (`keep` または `regrid`、既定 `regrid`)。仕様は `docs/fixed-phase-decimation.md`。
- トレース設定: 環境変数 `PLAYBACK_IVTC_TRACE` を優先し、未設定なら HKLM `SOFTWARE\PlaybackIVTC` の `Trace` を参照する。既定のログ出力先は `%PUBLIC%\PlaybackIVTC\trace.log`。関数入口を `> 名前`、出口を `< 名前 -> HRESULT` で記録する。ログは追記されるため、測定前に毎回削除する。

## 4. 現在進行中の作業
- 目的: IVTC ロジックの設計を、実動画の解析結果を踏まえて確定する。現在は、解析用のサンプルを積み重ねる段階で、[報告] 設計の確定の議論は、2026-12-08 にユーザーの指示で始めた (サンプルは引き続き足りない)。
- 対象: `docs/prior-art-survey.md` (先行研究の調査結果)、`docs/ivtc-design-options.md` (設計候補の比較と未決事項)、`docs/ivtc-cli-dump.md` (特徴量ダンプの仕様)、`docs/op-ed-feature-analysis.md` (OP / ED の解析結果)、`docs/program-cm-feature-analysis.md` (本編と CM 境界の解析結果)、`docs/still-scene-and-cm-boundary-analysis.md` (静止画と CM (2:2) の境界の解析結果)、`docs/cm-break-phase-analysis.md` (本編 → CM 7 本 → 本編を通した解析結果)、`docs/synthetic-evaluation.md` (疑似データ生成器と評価器の仕様)、`docs/mixed-cadence-test-video.md` (3:2 と 2:2 を混在させた試作映像の正解表と確認結果)、`docs/mixed-cadence-test-video-v2.md` (試作映像のスクリプト版 v2 の仕様と確認結果)。
- 進捗: [確定] 論文・特許の調査と設計候補の比較をドキュメントにまとめた。特徴量ダンプ用の `ivtc-cli dump` を実装し、OP と ED の 2 区間 (65 フレーム) と、本編 2 区間、CM 境界 2 区間 (各 600 フレーム) に加えて、静止画・口パク・スクロールを含む区間と、本編と CM (2:2) の境界の CSV 4 本を解析した。weave の向きは c と p の縞量の相対比較で決まり (絶対閾値には余裕がない)、位相は同じ番組の中で、静止画や SC を挟んでも一定だった。位相が絞れるまでは、横スクロールで SC から 3〜5 フレーム、口パクで 13〜26 フレームかかった。本編 → CM 7 本 → 本編を 1 本で通した CSV (4185 フレーム) では、CM 枠の前後で同じ番組の位相が 1 つずれた (r=2 から r=3、1 例のみ)。位相の推定が必要なのは間引きだけになる可能性がある [仮説]。[確定] ユーザーが ffmpeg で作った 3:2 / 2:2 の混在映像 (6 区間、1022 フレーム) を解析し、位相のずれと SC の有無が作り方どおりに出ることを確認した (`docs/mixed-cadence-test-video.md`、CSV は `docs/data/mixed-cadence.csv`)。[確定] その改良版として `scripts/make_test_video.py` を作り、SC あり / なしと位相ずれあり / なしの全組み合わせ、強い動き、静止区間を含む 1382 フレームの映像 (v2) を生成できるようにした。ユーザー環境 (ffmpeg n8.1.3) の CSV が正解表と全項目で一致した (`docs/mixed-cadence-test-video-v2.md`、CSV は `docs/data/mixed-cadence-v2.csv`)。試作映像は 73MB ほどになりリポジトリに置かないため、スクリプトから再生成する方針で、`.m2ts` と `.truth.json` は `.gitignore` に入れた。[確定] v2 の CSV を台本から作った正解で採点し、何もしないベースラインで評価器が物差しとして動くことを確認した (`weave_mismatches` と `combed_kept` が 420、`duplicate_outputs` が 210、3:2 の 7 区間すべてで位相は一致しない。`docs/synthetic-evaluation.md`)。[確定] 試作映像 v2 に対する合格基準 (`lost_sources` 0、`combed_kept` と `weave_mismatches` 14 以下、`duplicate_outputs` 7 以下、3:2 の 7 区間すべてでロック 5 フレーム以下) を `docs/synthetic-evaluation.md` に書いた。[確定] 口パク相当 (小さな領域だけが動く) の試作映像 v3 (`scripts/make_mouth_video.py`) を作り、縞が口の位置だけに出ていることを、デコードした画素から検証した (`scripts/verify_mouth_video.py`)。dump の縞量は実動画と同程度で、不規則に口を動かした区間は、位相が絞れるまで 15 と 18 フレームだった。ユーザー環境 (ffmpeg n8.1.3) でも、6 区間すべてで縞が正解表どおりに出て、CSV (`docs/data/test_mouth_v3.csv`) の集計 (`scripts/analyze_mouth_video.py`) はサンドボックスの ffmpeg 6.1.1 と同じだった (`docs/mouth-test-video-v3.md`)。[確定] 評価器の正解に口の開閉 (`Motion::Mouth`) を足し、台本から作った正解が v3 の CSV と、870 フレームすべてで、現在側と前側の両方の縞について一致することを確認した。何もしない判定の採点 (`weave_mismatches` 300、`combed_kept` 86、`duplicate_outputs` 150) を `docs/synthetic-evaluation.md` に記録した。[確定] 試作映像 v3 に対する合格基準 (ロックの許容は 26 フレーム、区間 4 を除いて `combed_kept` 13 以下、`duplicate_outputs` 20 以下、`weave_mismatches` 40 以下、`lost_sources` 0) を同じ文書に書いた。[確定] 本編の「6 秒の停止の後、ゆっくりスクロール」の CSV (`docs/data/yukkuri.csv`) を解析し、動き出し (frame 217) から位相が絞れるまで 3 フレームだった (口パクの 13〜26 フレームより短い)。位相は、SC をまたいでも全区間で同じだった (`docs/slow-scroll-analysis.md`、`scripts/analyze_yukkuri.py`)。台本から作った正解は、この CSV と、縞が弱い 3 フレームを除いて一致し、静止からスクロールの基準線と合格基準 (位相が絞れるまで 5 フレーム以下、`combed_kept` 2 以下、`duplicate_outputs` 1 以下、`weave_mismatches` 2 以下、`lost_sources` 0) を `docs/synthetic-evaluation.md` に書いた。[確定] CM 明けに出る 30i のテロップ (画面下部、右から左、約 20 秒) を、テロップありの CSV (`docs/data/telop.csv`) と、帯を切り取った対照 (`docs/data/telop_crop.csv`) で比べた。テロップ中は `comb_c_max` と `comb_p_max` が両方とも常に高く、片方だけが高い事象がほぼ消える (114 回が 1 回など) が、`comb_c_mean - comb_p_mean` と `sad_fs` が最小になる位置は、テロップの影響を受けず、対照と同じフレーム数で位相が絞れた (`docs/telop-analysis.md`、`scripts/analyze_telop.py`)。
  [確定] 固定位相の間引きと、出力タイムスタンプの 2 方式 (`keep`、`regrid`) を実装し、`ivtc-core` を `cargo test` で確認した。[報告] Windows 実機の MPC-HC で、3:2 の本編 1 本を 10 通り (位相 0 から 4、2 方式) 再生し、等間隔に見えたのは位相 4 だけだった (方式によらず)。A/V 同期のずれ、出力型の拒否、タイムスタンプの取り直し (`resyncs=`) はなかった。出力時刻のトレースは 2 方式で設計どおりだった (`regrid` は 417083 または 417084 間隔、`keep` は入力のままで 4 枚ごとに入力 2 フレーム分の間)。一方、`keep` と `regrid` の滑らかさの違いは目視で識別できなかった。[未確認] 契約テストの実行結果 (`docs/fixed-phase-decimation.md`)。
  [決定] 未決事項のうち、間引きでの位相の予測の使い方 (予測を主とし、重複の証拠で検証と修正をする併用) と、出力タイムスタンプの方式 (付け直しを採用し、定義は落とすフレームを区切りにした等分)、位相推定の形 (因果的な状態機械を基本にし、遅延窓の中で遡って適用する) に結論を出し、`docs/ivtc-design-options.md` の「決定事項」に書いた。位相の信頼度は、実データ 5 本と合成データ 2 本で試算して初期値を決めた (`docs/phase-confidence-analysis.md`)。縞のイベントのしきい値は、固定 0.6 では合成データ v2 で成立せず、床との相対にした。[確定] 誤りと 2:2 でのロックが残るのは、SC として検出できない境界の周辺 (v2 の 5 境界) で、3 つの対策では解消しなかった。
- 未解決事項:
  - [確定] CM 枠の前後で、同じ番組の位相は、1 例で違った。[未確認] 他の番組、他の CM 枠でも違うのか、同じになる場合があるのか。違う理由も [未確認]。
  - [未確認] SC を伴わず、静止からゆっくり動き出す区間で、位相が絞れるまでのフレーム数。
  - [未確認] 民放連技術規準 T031 と T035 に、映像の cadence の記載があるか (`docs/ivtc-design-options.md` の前提)。
  - [決定] 出力タイムスタンプは付け直しを採用し、落とさない区間は入力時刻のままにする。定義の実装は未着手で、`decimate.rs` の `regrid` は試作のまま (`docs/ivtc-design-options.md`)。[未確認] 決めた定義での、実機の A/V 同期。
  - [報告] 試験素材の入力型は `interlace=0x81 field1First=Some(false)` だった。[未確認] `AMINTERLACE_Field1First` を上位フィールド先 (TFF) と読み替えてよいか (NTSC の上位フィールドはフィールド 2 という記述からは、フィールド 2 先は上位先と読める [仮説])。間引きは使わず、weave の向きは縞量の相対比較で決める方針のため、読み替えが必要かも未定 (`docs/fixed-phase-decimation.md`)。
  - [報告] OP / ED の入りでケイデンスが変わるソースは稀で、サンプルが少ない。[確定] 任意の位相・SC をつなぐ疑似データ生成器と評価器を実装した (`docs/synthetic-evaluation.md`)。実動画のサンプルが少ない問題は残る。
  - [確定] max_block の事象を位相推定の第 1 の手がかりにする方式は、30i のテロップ中は使えない。`comb_c_mean - comb_p_mean` と `sad_fs` の最小位置を手がかりにする方式の検討が要る。
  - [未確認] 他のテロップ (高さ、速さ、半透明、画面上部、24p) で、同じ結果になるか。d のしきい値 (0.01〜0.02) が、`--coring` の変更や他の本編でも通用するか。
  - [未確認] 評価器の正解 (`FrameTruth`) で、「領域の一部が常に縞になる」30i のテロップをどう表すか。
  - [未確認] ゆっくり動く他のシーン (遠景のパン、ズームなど) で、位相が数フレームで絞れるか。解析した実動画は、スクロール 1 本だけ。
  - [確定] 実動画の床は GOP の位置で変わる (周期は 15 の倍数) が、振幅は小さい (`max_block` 0.121〜0.139)。v3 は実動画より大きく変わる (0.059〜0.264)。
  - [確定] 口の開閉の周期が 4 コマ (3:2 の 1 サイクルと同じ) だと、縞が位相 2 のフレームだけに出て、位相が 2 つの候補から絞れない。v3 の合格基準では、この区間に `lost_sources` 0 だけを求めた。[未確認] 実アニメで、この周期が続くことがあるか。続く場合に、重複の証拠など別の手がかりで位相を決められるか。
  - [未確認] 静止から「ゆっくり」動き出す区間、2:2 の静止区間、実アニメの絵柄・ノイズ・フェードを含む映像は、試作映像 v2 にもない (`docs/mixed-cadence-test-video-v2.md` の限界)。

## 5. 次のステップ
1. 実動画の解析結果から設計を確定し、`docs/ivtc-design-options.md` に反映する。位相の予測の使い方、出力タイムスタンプの方式、位相推定の形は決定済み。残る未決事項 (位相の信頼度の残り (SC として検出できない境界での変化点の位置、位相を捨てる条件、重複の証拠との食い違いの判定)、間引きの上限、weave の選択の相対比較の形、2:2 の判定の形) を、ユーザーの指示で 1 つずつ進める。完了の判断基準は、これらに結論が出ていること。
2. 確定した設計で `ivtc-core` に IVTC (位相推定・weave の選択・間引き) を実装し、疑似データと試作映像 v2 で採点する。

## 6. 参考資料

- `docs/vapoursynth-ivtc-reference.md`
  - VapourSynth 版の実装詳細・アルゴリズム・既知の整理ポイント。
- `docs/mpc-hc-dmo-notes.md`
  - MPC-HC・DMO Wrapper・DirectShow に関する技術的な知見。
- `docs/scene-change-cadence-instability.md`
  - シーンチェンジ前後のケイデンス不安定に関する観測結果。
- `docs/prior-art-survey.md`
  - 論文、特許、TIVTC の調査結果と、別系統レポートとの照合。
- `docs/ivtc-design-options.md`
  - 設計候補の比較、実動画で確かめたいこと、未決事項。
- `docs/phase-confidence-analysis.md`
  - 位相の推定器の信頼度 (縞のイベントのしきい値、スコアとロックの条件、SC の扱い、遡りの窓) の試算と、再現方法 (`scripts/analyze_phase_confidence.py`)。
- `docs/fixed-phase-decimation.md`
  - 固定位相の間引き試作の仕様 (環境変数、出力タイムスタンプの方式、出力メディアタイプ、フィールド順) と、実機での検証手順と結果。
- `docs/ivtc-cli-dump.md`
  - `ivtc-cli dump` の使い方と CSV の列の定義。
- `docs/op-ed-feature-analysis.md`
  - OP / ED の CSV とラベルを突き合わせた結果と、設計への示唆。
- `docs/program-cm-feature-analysis.md`
  - 本編と CM 境界の解析結果と、madVR の観察。
- `docs/still-scene-and-cm-boundary-analysis.md`
  - 静止画・口パク・スクロールを含む区間と、本編 (3:2) と CM (2:2) の境界の解析結果。
- `docs/cm-break-phase-analysis.md`
  - 本編 → CM 7 本 → 本編を 1 本で通した CSV の解析結果 (CM 枠の前後の位相)。
- `docs/synthetic-evaluation.md`
  - 疑似データ生成器と評価器の仕様、評価指標の定義、限界。
- `docs/mixed-cadence-test-video-v2.md`
  - 試作映像のスクリプト版 (v2) の仕様、区間ごとの正解表、確認結果、ffmpeg の版による差、限界。
- `docs/mixed-cadence-test-video.md`
  - 3:2 と 2:2 を混在させた試作映像の作り方、区間ごとの正解表、確認結果と限界。
- `scripts/make_test_video.py`、`scripts/analyze_test_video.py`
  - 試作映像 v2 を作るスクリプトと、その CSV を正解表と照合するスクリプト (正解表は `make_test_video.py` の `plan()`)。
- `docs/mouth-test-video-v3.md`
  - 口パク相当の試作映像 (v3) の仕様、区間ごとの正解表、縞が口の位置だけに出ていることの検証、実動画との比較、限界。
- `docs/telop-analysis.md`、`scripts/analyze_telop.py`
  - CM 明けの 30i のテロップが、縞の事象と位相の推定に与える影響の解析結果 (テロップありと、帯を切り取った対照の比較) と、それを再現するスクリプト。使った CSV は `docs/data/telop.csv` と `docs/data/telop_crop.csv`。
- `docs/slow-scroll-analysis.md`、`scripts/analyze_yukkuri.py`
  - 本編の「静止の後、ゆっくりスクロール」の CSV (`docs/data/yukkuri.csv`) の解析結果 (動き出しから位相が絞れるまで、床、GOP) と、それを再現するスクリプト。
- `scripts/make_mouth_video.py`、`scripts/verify_mouth_video.py`、`scripts/analyze_mouth_video.py`
  - 口パク相当の試作映像 v3 を作るスクリプトと、縞の位置と数を正解表と照合するスクリプト、`docs/data/test_mouth_v3.csv` を集計して `docs/mouth-test-video-v3.md` の数値を再現するスクリプト (正解表は `make_mouth_video.py` の `plan()`)。
- `scripts/analyze_cadence.py`、`scripts/analyze_still_scene.py`、`scripts/analyze_op_ed.py`、`scripts/analyze_cm_break.py`、`scripts/analyze_mixed_cadence.py`
  - `docs/` の 5 つの解析結果を再現するスクリプト。使った CSV は `docs/data/` にある。
