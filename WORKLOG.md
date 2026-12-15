# WORKLOG

最終更新: 2026-12-14

## 1. 目的

VapourSynth C++ 版の IVTC を、Rust 製 DirectShow DMO として作り直す。

- 設計と初版の範囲: `docs/ivtc-design-options.md`
- 検証ルール: `docs/verification.md`
- 合格基準: `docs/synthetic-evaluation.md`

## 2. 現在の状態

- DMO に IVTC を組み込んだ (`PLAYBACK_IVTC=1`)。デバッグビルドの実機で縞は出なかった。リリースビルドの速度と A/V 同期は未確認。
- 位相推定、2:2 の判定、weave の選択、間引きは `ivtc-core` の `detector` に実装した。
- 段階 1 (指針)、段階 2 (削除)、段階 3 (判定の移植)、段階 4 (整理)、段階 5 (出力) は完了。
- 既知の制限: v2 の 2 区間は、2:2 に移る直前の 1 フレームが位相なしになり、`phase_locks` が不合格。そのフレームは間引き対象ではなく、出力は変わらない。
- 既知の制限: SC が出ずに位相が変わると、古い位相が残る間にソースを失う。`tests/synth.rs` の台本では 48 フレームで 10 枚。重複の証拠による修正は初版に入れておらず、段階 6 の実機確認で扱いを決める。

## 3. 次のステップ

段階 6 の残り: `docs/ivtc-device-check.md` の手順で、本編、CM、OP / ED を実機で確認する。
