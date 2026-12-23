# WORKLOG

最終更新: 2026-12-23

## 1. 目的

VapourSynth C++ 版の IVTC を、Rust 製 DirectShow DMO として作り直す。

- 設計と初版の範囲: `docs/ivtc-design-options.md`
- 検証ルール: `docs/verification.md`
- 合格基準: `docs/synthetic-evaluation.md`

## 2. 現在の状態

- 初版の IVTC は DMO に組み込み済み (`PLAYBACK_IVTC=1`)。リリースビルドの実機で、滑らか、A/V のずれなし、縞なしを確認した (2:2 と weave の修正より前)。
- MPC-HC を使わずに、`ivtc-cli run` (`docs/ivtc-cli-run.md`) で判定を再現し、`ivtc-cli score` (`docs/ivtc-cli-score.md`) で 3:2 テレシネ前の映像を正解に採点できる。
- Sol Levante (CC BY 4.0、映像はコミットしない) の 1920x1080 テレシネは、`combed=1`、`excess=1`、`lost=0`。残りは 4748 の weave (`docs/ivtc-findings.md`) と冒頭の位相確定前。
- 30i のテロップとロゴを合成するスクリプトがある (`docs/overlay-test-video.md`)。
- 既知の制限: SC が出ずに位相が変わると、古い位相が残る間にソースを失う。動きが小さいと、位置を優先するため weave も誤りうる [仮説]。

## 3. 次のステップ

- Sol Levante に `scripts/make_overlay_video.py` で合成し、`--zones on` と `off` を採点して比べる (`docs/overlay-test-video.md`)。完了は、除外ありの `combed` と `excess` が合成なしから悪化しないかを示すこと。
- テロップのない素材でも除外が働く (Sol Levante で下部 約 42%、左上 約 35%)。上の比較と実機の `TLP`、`LOGO` 表示で、30i の証拠の判定を見直すか決める。
- 2:2 を含む録画を `ivtc-cli dump` し、2:2 の検出が遅れたり漏れたりしないかを確認する (必要回数を 12 にした影響)。
- 実機でアニメ 1 本を通して再生し、CM を除いた区間の CB が 0 かを確認する。
- `ivtc-cli score` を `docs/verification.md` の合否の根拠に加えるかを決める。
