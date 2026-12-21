# AGENTS.md — workflows

## 概要

- `Seduce0068` 配下リポジトリから参照される GitHub Actions 再利用可能ワークフロー集。
- `self-test.yml` が全ワークフローの YAML 構文・40 桁 commit SHA ピン留め・`bash -n` および主要ゲートの回帰テストを検証する。

## 変更・レビュー規約

- 外部 `uses:` は必ず最新安定版の **40 桁 commit SHA** でピン留めし、`runs-on:` は `ubuntu-latest` ではなく `ubuntu-24.04` 等で固定する。
- ワークフローのロジックを変更・追加したら、`self-test.yml` に抽出実行型の回帰テストを追加し、ローカルで YAML / `bash -n` / 回帰テストを通す。
- 必須級の理由がない限り、スクリプトや補助ツールは **Rust**（単一ファイルは `rust-script` 等）を標準採用する。非 Rust を使う場合は理由（ランタイム制約・最小 CI グルー等）を明記する。
- 機密情報・ローカル絶対パス・private リポジトリ依存を混入させない。
- コミットメールは GitHub noreply を使い、PR 本文に `Author-Harness: <harness>` を 1 行含める。
