# WORKLOG

最終更新: 2026-11-29、記法: [確定] はログ・ソース・テストで確認済み、[報告] はユーザー報告、[仮説] は未検証の推測、[未確認] は未調査事項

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
- `crates/ivtc-core`: 純 Rust、DirectShow 非依存のコア ライブラリ。`nv12`、`video_info`、`delay_queue`、`passthrough`、`features` (縞量と差分の特徴量) を実装済み。
- `crates/ivtc-dmo` (cdylib): COM の手書き実装 (`IMediaObject`)、レジストリ登録 (`DMORegister`、`VIDEO_EFFECT` カテゴリ、NV12 入出力)、トレース機能を含む DMO 本体。CLSID は `{D4B4B989-6B2A-4D0C-8C47-5D3F5CA5A7A1}`。
- `crates/ivtc-cli`: 解析用 CLI。`dump` サブコマンドが NV12 の raw を標準入力から読み、フレームごとの特徴量を CSV で出力する。仕様は `docs/ivtc-cli-dump.md`。IVTC の判定は含まない。
- `crates/xtask`: ビルド・登録・トレース制御用のタスク ランナー。サブコマンドは `build`、`register`、`unregister`、`reinstall`、`check`、`trace-on [path|debug]`、`trace-off`。
- クレートとエディション: `windows` および `windows-core` は `=0.62.2` に固定し、Rust edition 2024 を使用。
- 遅延パススルー設定: 環境変数 `PLAYBACK_IVTC_DELAY` (既定値 `0`) で遅延フレーム数を指定可能。
- トレース設定: 環境変数 `PLAYBACK_IVTC_TRACE` を優先し、未設定なら HKLM `SOFTWARE\PlaybackIVTC` の `Trace` を参照する。既定のログ出力先は `%PUBLIC%\PlaybackIVTC\trace.log`。関数入口を `> 名前`、出口を `< 名前 -> HRESULT` で記録する。ログは追記されるため、測定前に毎回削除する。

## 4. 現在進行中の作業
- 目的: IVTC ロジックの設計を、実動画の解析結果を踏まえて確定する。
- 対象: `docs/prior-art-survey.md` (先行研究の調査結果)、`docs/ivtc-design-options.md` (設計候補の比較と未決事項)、`docs/ivtc-cli-dump.md` (特徴量ダンプの仕様)、`docs/op-ed-feature-analysis.md` (OP / ED の解析結果)、`docs/program-cm-feature-analysis.md` (本編と CM 境界の解析結果)、`docs/still-scene-and-cm-boundary-analysis.md` (静止画と CM (2:2) の境界の解析結果)。
- 進捗: [確定] 論文・特許の調査と設計候補の比較をドキュメントにまとめた。特徴量ダンプ用の `ivtc-cli dump` を実装し、OP と ED の 2 区間 (65 フレーム) と、本編 2 区間、CM 境界 2 区間 (各 600 フレーム) に加えて、静止画・口パク・スクロールを含む区間と、本編と CM (2:2) の境界の CSV 4 本を解析した。weave の向きは c と p の縞量の相対比較で決まり (絶対閾値には余裕がない)、位相は同じ番組の中で、静止画や SC を挟んでも一定だった。位相が絞れるまでは、横スクロールで SC から 3〜5 フレーム、口パクで 13〜26 フレームかかった。位相の推定が必要なのは間引きだけになる可能性がある [仮説]。
- 未解決事項:
  - [未確認] CM 枠の前後で、同じ番組の位相が同じか。既存の CSV では、CM の前後の片側で 3:2 の位相が得られず、比べられない。
  - [未確認] SC を伴わず、静止からゆっくり動き出す区間で、位相が絞れるまでのフレーム数。
  - [未確認] 民放連技術規準 T031 と T035 に、映像の cadence の記載があるか (`docs/ivtc-design-options.md` の前提)。
  - 間引きで位相の予測をどう使うか (重複の証拠のみ、位相の予測の併用、窓付きの系列推定の利用) が未決。
  - 出力タイムスタンプの方式 (入力時刻の保持、24000/1001 への付け直し) が未決で、EVR での表示は [未確認]。
  - [報告] OP / ED の入りでケイデンスが変わるソースは稀で、サンプルが少ない。[仮説] 通常のソースを任意の位相でつなぐ疑似データで補う案がある。

## 5. 次のステップ
1. CM 枠の前後を含む長尺の CSV を 1 本作って共有する。完了の判断基準は、CM 枠の前後で、同じ番組の位相が同じか違うかを CSV から答えられること。
   - 前提条件:
     - `ffmpeg`、`ffprobe`、`ivtc-cli` が使える。
     - 録画 TS の中から、本編 → CM 枠全体 → 本編の再開が、通して含まれる区間を選ぶ。CM 枠の中は 3:2 と 2:2 のどちらでもよい。
     - CM の前と再開後の本編に、動きのある場面 (スクロールや口パクなど) を 5 秒以上ずつ含める。静止画だけでは位相が取れない。
   - 事前に控えるもの: 本編が終わる時刻と、本編が再開する時刻 (秒)。MPC-HC のコマ送りか、`ffprobe` で確認する。
   - 実行コマンド (`<開始>` は本編が終わる約 10 秒前、`<長さ>` は CM 枠の長さ + 20 秒前後。`--width` と `--height` は入力の解像度に合わせる):
     ```
     ffmpeg -ss <開始> -t <長さ> -i in.ts -an -fps_mode passthrough -pix_fmt nv12 -f rawvideo - \
       | ivtc-cli dump --width 1440 --height 1080 --field-order tff > cm-break.csv
     ```
   - 期待する結果: メモを足す前の CSV の行数 (ヘッダーを除く) が、標準エラー出力に出る処理したフレーム数と一致する。前後の余白を含めて 120〜210 秒の区間なら、約 3600〜6300 行になる。
   - 確認ポイント:
     - `ffprobe` のフレーム数と行数が、数フレームの差に収まる (`docs/ivtc-cli-dump.md` の「使い方」)。
     - 共有する CSV の先頭に、メモとして、分かる範囲で、本編が終わる SC、CM どうしの SC、本編が再開する SC の frame 番号と、各 CM が 3:2 か 2:2 かを書く。
2. 実動画の解析結果から設計を確定し、`docs/ivtc-design-options.md` に反映する。完了の判断基準は、未決事項 (位相推定の方式、出力タイムスタンプ、間引きの上限) に結論が出ていること。
3. 確定した設計で `ivtc-core` に IVTC を実装する。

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
- `docs/ivtc-cli-dump.md`
  - `ivtc-cli dump` の使い方と CSV の列の定義。
- `docs/op-ed-feature-analysis.md`
  - OP / ED の CSV とラベルを突き合わせた結果と、設計への示唆。
- `docs/program-cm-feature-analysis.md`
  - 本編と CM 境界の解析結果と、madVR の観察。
- `docs/still-scene-and-cm-boundary-analysis.md`
  - 静止画・口パク・スクロールを含む区間と、本編 (3:2) と CM (2:2) の境界の解析結果。
- `scripts/analyze_cadence.py`、`scripts/analyze_still_scene.py`、`scripts/analyze_op_ed.py`
  - `docs/` の 3 つの解析結果を再現するスクリプト。使った CSV は `docs/data/` にある。
