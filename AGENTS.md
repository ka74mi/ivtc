# AGENTS.md

このファイルは、このリポジトリで作業するすべてのコーディングエージェント向けの共通指示。

## 1. プロジェクト概要

- 日本の地上波アニメを録画した MPEG-2 TS を対象に、Rust 製 IVTC フィルターを開発する。
- Windows 向け DirectShow DMO として実装し、MPC-HC から利用する。
- Windows API 連携には `windows-rs` を使用し、MSVC ツールチェーンを基本とする。
- 対象映像形式は NV12 / 8-bit。10-bit 対応は対象外とする。

## 2. 開発環境・制約

- 実行環境は Windows (sudo が利用できる PowerShell)。開発ディレクトリは `C:\Users\ka74mi\workspace\ivtc`。
- 最新の修正版は `https://github.com/ka74mi/ivtc` を clone して取得する。
- Linux の作業サンドボックスで `cargo check`、`cargo clippy`、`cargo test`、`cargo fmt` を実行できるのは `ivtc-core`、`ivtc-cli`、`xtask` のみ。
- `ivtc-dmo` は `windows-core` が Linux でコンパイルできないため、ビルドもテストも ユーザーの Windows 環境でしか確認できない。

## 3. 基本ルール

- 作業開始時に `WORKLOG.md` の内容を必ず確認する。必要に応じて `docs/*.md` の内容も確認する。
- ユーザーが明示的に依頼した範囲だけを作業し、開始前に必ず確認をとる。
- 作業開始時の前置きとして、指示の復唱や遵守宣言は行わない。
- 判断に必要な情報が足りない場合はユーザーに質問する。
- ユーザーに検証を依頼する際は、ユーザーが背景や手順を把握している前提で進めない。前提条件・実行コマンド・期待する結果・確認ポイントを具体的にリストで列挙する。
- 依頼範囲外の機能追加や過剰設計の提案は行わない。わずかな改善のために複雑な仕組みや過大な労力を持ち込まない。
- 日本語など UTF-8 のマルチバイト文字を含むテキストに `cut -c` を使用しない。

## 3. ドキュメント運用

- ドキュメントの作成・編集・更新を行う前に、そのセッション内で未読の場合に限り `.claude/skills/documentation-guidelines/SKILL.md` を読み、内容に従う。

## 4. Git・ブランチ・PR 運用

- コミット、ブランチ作成、PR 作成、パッチ作成・納品を行う前に、そのセッション内で未読の場合に限り `.claude/skills/documentation-guidelines/SKILL.md` を読み、内容に従う。

## 5. 実装方針

- コードの実装・変更を行う前に、そのセッション内で未読の場合に限り `.claude/skills/documentation-guidelines/SKILL.md` を読み、内容に従う。
