---
name: git-workflow
description: コミット、ブランチ作成、PR 作成、パッチ作成・納品に関する作業手順。これらの作業を行う際に使用する。
---

# Git Workflow

## 1. 運用方針

- `main` は保護ブランチなので直接コミットしない。
- PR 単位で変更を整理して CI 通過後に Squash and merge でマージする。
- ユーザーが `.patch` を手動で適用・確認・コミットする。

## 2. コミット規約

- 1 つの機能は「モデル・実装・テスト・ドキュメント」などの役割ごとに小さなコミットへ分ける。
- Conventional Commits に従い、概要は日本語で記載する。
- 必要に応じて `feat(scope): ...` のような scope を使ってよい。

## 3. パッチの作成・納品

- パッチ作成前に `bash scripts/verify.sh` を通す。
- 作業成果は `git format-patch` で `.patch` ファイルとして出力し、zip で提供する。
- パッチファイルの名義には `From: KA74MI <83160799+ka74mi@users.noreply.github.com>` を使用する。

## 4. 作業手順の提示

- 一連の手順を、実行順に沿って以下の例のように `&&` でつないだ 1 つのコードブロックにまとめて提示する。先頭に `git switch main` `git pull` は不要。

```powershell
git switch -c {BRANCH_NAME} &&
git am @(Get-ChildItem -Filter 000*.patch | Sort-Object Name | ForEach-Object Name) &&
Remove-Item 000*.patch &&
git push -u origin HEAD &&
gh pr create --title "{TYPE}: {DESCRIPTION}" --body "{PR_BODY}" &&
Start-Sleep -Seconds 10 &&
gh pr checks --watch &&
gh pr merge --squash --delete-branch &&
git fetch --prune
```
