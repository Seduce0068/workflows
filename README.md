# workflows

個人リポジトリ共通の GitHub Actions 再利用可能ワークフロー置き場。

## rust-gates.yml

Rust リポジトリ向けの標準検証ゲート。ローカルの標準検証ループと同じ順序で
実行する。

1. `cargo fmt --all -- --check`
2. `cargo check --all-targets`（既定で `--locked`）
3. `cargo test --all-targets`（既定で `--locked`）
4. `cargo clippy --all-targets -- -D warnings -D clippy::undocumented_unsafe_blocks`（既定で `--locked`、`clippy_args` を追記）
5. `cargo audit`（任意。`audit: true` のとき）
6. `extra_gates`（呼び出し側が指定する追加ゲート）

呼び出し例（Tauri アプリの想定）:

```yaml
name: CI

on:
  push:
    branches:
      - master
  pull_request:
  workflow_dispatch:

concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: true

permissions:
  contents: read

jobs:
  gates:
    uses: Seduce0068/workflows/.github/workflows/rust-gates.yml@v1
    with:
      apt_packages: |
        libwebkit2gtk-4.1-dev
        libayatana-appindicator3-dev
      wasm_targets: wasm32-unknown-unknown
      extra_gates: |
        cargo check -p my-core --target wasm32-unknown-unknown --locked
        cargo check -p my-web --target wasm32-unknown-unknown --locked
```

### 入力

| 名前 | 型 | 既定 | 説明 |
| --- | --- | --- | --- |
| `apt_packages` | string | `""` | apt で追加導入するパッケージ（空白・改行区切り） |
| `rust_toolchain` | string | `stable` | rustup のツールチェーン名（非既定指定は入力優先、既定 `stable` は `rust-toolchain(.toml)` 優先） |
| `wasm_targets` | string | `""` | `rustup target add` する対象（カンマ区切り） |
| `extra_gates` | string | `""` | 固定ゲートの後に実行する追加コマンド |
| `clippy_args` | string | `""` | clippy の `-D warnings` に追記する引数 |
| `env_vars` | string | `""` | ゲート前に `$GITHUB_ENV` へ追加する環境変数 |
| `working_directory` | string | `"."` | `Cargo.toml` のあるディレクトリ |
| `locked` | boolean | `true` | 各 cargo ゲートに `--locked` を付ける |
| `audit` | boolean | `false` | `cargo audit` による依存関係監査を実行する |
| `runner` | string | `ubuntu-26.04` | 実行するランナー |
| `timeout_minutes` | number | `60` | ジョブのタイムアウト（分） |
| `warn_rs_bytes` | number | `50000` | 1ファイルあたりの `.rs` バイト数警告しきい値（`0` で無効） |
| `max_rs_bytes` | number | `0` | 1ファイルあたりの `.rs` バイト数上限（超過で失敗。`0` で無効、推奨 `65536`） |
| `deny_prod_unwrap` | boolean | `false` | 本番ターゲット（`--lib --bins`）で `clippy::unwrap_used` / `expect_used` を禁止する |

`clippy_args` は `-- -D warnings` の後ろに追記される
（例: `-A clippy::module-inception`）。

### 運用メモ

- 呼び出し側で `permissions: contents: read` と `concurrency` を設定する。
- `Cargo.lock` をコミットしていないリポジトリは `locked: false` を指定する。
- テスト用の環境変数は `env_vars` で渡す（呼び出し側の `env:` は再利用側へ
  伝播しない）。KEY は英数字と `_`、VALUE は英数字と `_./:+@%,=` と空白のみを
  許可し、範囲外はワークフロー冒頭で失敗する。
- 参照はタグ `v1`（または 40 桁 commit SHA）にピン留めする。破壊的変更は `v2` を切る。
- **`v1` タグの巻き戻し（non-fast-forward / 削除）防止**: 各呼び出しリポへ祖先チェックを配布する代わりに、本リポジトリ側の GitHub Repository Tag Ruleset（対象 `refs/tags/v1`、ルール `non_fast_forward` + `deletion`、`enforcement: active`）で強制する。
- 40 桁 SHA に固定する場合は、参照先コミットに対象 reusable workflow ファイルが存在することを確認する（例: `repo-hygiene.yml` / `non-rust-script-guard.yml` は現行 v1/master HEAD `1f414990afb6a3fdc2c790806e87bce5770d1dc2` には存在するが、より古いコミットには存在しない場合がある）。
- このリポジトリは public（2026-10-17 公開、2026-12-04 に再公開）。public・private を問わず
  どのリポジトリからも参照できる（private 提供側で必要だった Access
  設定は不要）。
- 監査ゲートは `audit: true` で有効化する。脆弱性検出時に失敗し、
  unmaintained 等の warning は既定では失敗しない。ignore は各
  リポジトリの `.cargo/audit.toml` で管理する。`--deny warnings` に
  したい場合は `extra_gates` に `cargo audit --deny warnings` を
  追加する。
- `self-test.yml` が `fixtures/` のクレートに対して回帰テストを実行する
  （push ごとに検証される）。
- Tauri と `rumdl`（`tikv-jemalloc-sys`）を含むビルドが既定のランナー
  ディスクを超えるため、GitHub ホスト Linux ランナーではジョブ冒頭で
  不要な同梱物（`/usr/share/dotnet`・`/usr/local/lib/android`・`/opt/ghc`）を削除する。
- `Swatinem/rust-cache` によるリモートビルドキャッシュは GitHub ホストランナー
  （`runner.environment == 'github-hosted'`）でのみ実行する。`self-hosted` ランナーでは
  ローカルディスク上の `target/` をそのまま再利用し、リモートへの圧縮・アップロード滞留を防ぐ。
- 呼び出し側でさらに容量が必要なら、`env_vars` に
  `CARGO_PROFILE_DEV_DEBUG=0`・`CARGO_PROFILE_TEST_DEBUG=0`・
  `CARGO_INCREMENTAL=0` を渡す。
- 秘密情報は渡さない（`secrets` は使わず、入力は `with` のみ）。
- ツールチェーン指定は共有 `RUSTUP_HOME` での並列ジョブ競合を防ぐため `rustup default` を使用せず `$GITHUB_ENV` の `RUSTUP_TOOLCHAIN` で行う。優先順位は「`rust_toolchain` に既定の `stable` 以外を明示した場合は入力優先、既定 `stable` のままリポジトリ（`working_directory` からリポジトリルートまで親方向へ探索。リポジトリ外は失敗）に `rust-toolchain(.toml)` がある場合はファイル優先（その実効ツールチェーンを自動解決して導入確認）」となる。
- `apt_packages` は Debian/Ubuntu Linux ランナーでのみ適用され、非 Linux ランナー・非 Debian Linux（`apt-get` 不在）・root / パスワードなし `sudo` 不在環境では警告を出して自動導入をスキップする（導入済みパッケージは `dpkg-query` で事前判定し、不要な `sudo apt-get` を回避する）。
- `self-hosted` ランナーでは、ツールチェーンおよび `wasm_targets` の導入判定〜追加を Linux では `${RUSTUP_HOME:-$HOME/.rustup}/.rustup-install.lock` 上の `flock -w 300` で、非 Linux や `flock` 不在環境では `mkdir` ベースのポータブルロック（`${RUSTUP_HOME:-$HOME/.rustup}/.rustup-install.lock.d`、最大 300 秒待機）で直列化する。共有 `RUSTUP_HOME` は runner / systemd ユニットで設定し、`RUSTUP_TOOLCHAIN` は `rust-toolchain(.toml)` との競合（不一致時は fail-closed）を避けるため runner 側で固定せず `rust_toolchain` 入力で指定する。`env_vars` での `RUSTUP_HOME` / `RUSTUP_TOOLCHAIN` 指定は禁止（大文字小文字を問わず入力検証段階で fail-closed）。`rust-toolchain(.toml)` の TOML 解析には Python 3.11+（`tomllib`）または `tomli`（`python3` / `python` を自動探索）が必要で、`[toolchain]` で `channel` を省略したファイルも fail-closed となる。

## secret-gates.yml

シークレットスキャンゲート。Betterleaks で Git 履歴全体を走査し、認証情報を
検出すると失敗する。ローカルの pre-commit スキャンと併せ、CI を最終ゲート
として使う。Rust 以外のリポジトリからも呼び出せる。

呼び出し例:

```yaml
permissions:
  contents: read

concurrency:
  group: secret-scan-${{ github.ref }}
  cancel-in-progress: true

jobs:
  secret-scan:
    uses: Seduce0068/workflows/.github/workflows/secret-gates.yml@v1
```

### 入力

| 名前 | 型 | 既定 | 説明 |
| --- | --- | --- | --- |
| `betterleaks_version` | string | `v1.10.1` | 導入する Betterleaks の v1 タグ |
| `go_version` | string | `1.26` | `go install` に使う Go ツールチェーン |
| `runner` | string | `ubuntu-26.04` | 実行するランナー |
| `timeout_minutes` | number | `15` | ジョブのタイムアウト（分） |

### 運用メモ

- 判定は Betterleaks の終了コードで行う。出力文字列の有無に依存しないため、
  メッセージ変更や非ゼロを返さない版でも検出を取り逃さない。
  ただし非ゼロを返さない版を使う場合は入力バージョンを固定して母体を検証する。
- バージョンは v1 タグに固定する。v2 は RC のため本番では使わない。
- `self-test.yml` の `secret-gates` ジョブが、提供側リポジトリ自体を
  スキャンして回帰テストする。
- スキャナは全履歴を読むため、checkout では `fetch-depth: 0` を使う。

## security-gates.yml

セキュリティ・PII・identity ゲート。PR/push 向けの差分検査（`mode: diff`）と、
定期監査・手動実行向けの全履歴検査（`mode: full`）の 2 モードを提供する。

`self-test.yml` の `security-gates-regression` ジョブで YAML・bash 構文、noreply identity、汎用/固有 PII パターン、`hygiene-allow:`、変更画像検出の回帰検証を実施し、PR 時は `security-gates-diff` ジョブで `mode: diff` を直接実行します。なお full モードは identity 検査と Betterleaks のみで、PII 正規表現スキャン（diff モードの `HYGIENE_PII_PATTERNS`）は実施しません。

- `mode: diff`（既定）:
  1. コミット範囲の author / committer が GitHub noreply メールであるかを検証
  2. 追加行に対する汎用 PII 正規表現ゲート（ホームパス、`.ts.net` 等）と Secret 固有 PII 正規表現（`HYGIENE_PII_PATTERNS`）の検査（`hygiene-allow:` コメントで明示除外可）
  3. Betterleaks による差分スキャン（`--no-banner --redact --exit-code 1`）
  4. 変更画像（`png`, `jpg`, `jpeg`, `webp`, `gif`, `bmp`）の検出と警告、および Linux ランナー上での `tesseract-ocr` による非ブロッキング OCR 補助出力
- `mode: full`:
  1. 全履歴の author / committer noreply メール検証
  2. Betterleaks による全履歴スキャン（`--no-banner --redact --exit-code 1`）

呼び出し例:

```yaml
permissions:
  contents: read

concurrency:
  group: security-gates-${{ github.ref }}
  cancel-in-progress: true

jobs:
  diff-gates:
    if: github.event_name != 'schedule'
    uses: Seduce0068/workflows/.github/workflows/security-gates.yml@v1
    with:
      mode: diff
    secrets:
      HYGIENE_PII_PATTERNS: ${{ secrets.HYGIENE_PII_PATTERNS }}

  full-audit:
    if: github.event_name == 'schedule' || github.event_name == 'workflow_dispatch'
    uses: Seduce0068/workflows/.github/workflows/security-gates.yml@v1
    with:
      mode: full
```

### 入力

| 名前 | 型 | 既定 | 説明 |
| --- | --- | --- | --- |
| `mode` | string | `diff` | 実行モード（`diff` または `full`。それ以外は fail-closed で失敗） |
| `base_sha` | string | `""` | `diff` モード時の比較元 SHA（未指定時は自動判定） |
| `head_sha` | string | `""` | `diff` モード時の比較先 SHA（未指定時は `github.sha`） |
| `betterleaks_version` | string | `v1.10.1` | 導入する Betterleaks の v1 タグ |
| `go_version` | string | `1.26` | `go install` に使う Go ツールチェーン |
| `runner` | string | `ubuntu-26.04` | 実行するランナー |
| `timeout_minutes` | number | `15` | ジョブのタイムアウト（分） |

### シークレット

| 名前 | 必須 | 説明 |
| --- | --- | --- |
| `HYGIENE_PII_PATTERNS` | 任意 | 固有 PII 正規表現リスト（1 行 1 正規表現、`#` 行と空行は無視。省略時は汎用パターンのみ検査） |

### 運用メモ

- `inputs.mode` が `diff` / `full` 以外の値のときは `validate-inputs` ジョブがエラー終了する（fail-closed）。
- `wf-check` は `PATH` 上に事前導入済みであればそれを再利用し、未導入時は Linux `x86_64` のピン留め済みリリースバイナリを SHA256 検証付きで取得する。公式バイナリ未提供の OS/アーキテクチャでは警告を出して `wf-check` ステップをスキップする（強制したい場合は `PATH` に事前導入するか Linux `x86_64` ランナーを使用する）。
- 変更画像の OCR 補助は `tesseract-ocr` 導入を含めて `runner.os == 'Linux'` のときのみ実行され、非 Debian 環境や root / パスワードなし `sudo` 不在環境では自動導入をスキップして非ブロッキングで継続する（警告と `$GITHUB_STEP_SUMMARY` への出力のみ）。

## pr-harness-guard.yml

クロスハーネスレビューにおける PR 本文の `Author-Harness:` 申告を厳格検証するゲート。
書き出し時の表記揺れ（別名・バッククォート・箇条書き・括弧追記・複数重複競合）を CI で防止する。

既定で許可される正規トークン（小文字固定）: `dsh` / `agy` / `opencode` / `gemini` / `human` / `claude`（`allow_bot: true` 時は `bot` も許可）。
任意入力 `extra_allowed_harnesses`（カンマ区切り）を指定すると、`Author-Harness:` / `Co-Author-Harness:` の双方で追加トークンを許可できる（ASCII 英数字・`_`・`-` のみ、小文字正規化、空要素・不正文字・`allow_bot: false` 時の `bot` 指定は fail-closed）。
モデル名や実行環境は混ぜず、`Author-Model:` や `Author-Env:` など別行へ分離する。

### DSH minor-fix fast-path 運用メモ

- **DSH が小規模修正 PR を新規作成する場合**: 独立行 `Author-Harness: dsh` を記載し、別ハーネス（`agy` / `opencode` / `human` 等）が差分レビューと承認・マージを行う（自己承認・自己マージ禁止）。
- **他ハーネス作成 PR に DSH（または別ハーネス）が軽微修正コミットを追加する場合**: 元の `Author-Harness: <primary>` 行は単一のまま維持し、必要に応じて独立行 `Co-Author-Harness: <token>`（カンマ区切り・複数行可）で追加貢献ハーネスを記録できる。`Co-Author-Harness:` は任意（省略時は完全後方互換）で、記載された場合のみ `Author-Harness:` と同じ正規トークン集合で検証する。

呼び出し例:

```yaml
name: pr-harness-guard

on:
  pull_request:
    types: [opened, edited, synchronize, reopened]

permissions:
  contents: read

concurrency:
  group: pr-harness-guard-${{ github.ref }}
  cancel-in-progress: true

jobs:
  check-author-harness:
    uses: Seduce0068/workflows/.github/workflows/pr-harness-guard.yml@v1
```

### トリガー制約（SKIPPED 素通り防止）

- 呼び出し側は必ず `on: pull_request:` を使用し、**`pull_request_target` および `on.pull_request.paths` / `paths-ignore` を禁止**する（GitHub Actions では `paths` フィルタ等でジョブが `SKIPPED` になると Required Check が成功扱いとなり素通りするため）。
- `pr-harness-guard.yml` 自体は `pull_request_target` で呼ばれた場合にサイレント `SKIPPED` にせず明示エラー終了する。さらに `ci-drift-guard.yml` でも `pull_request_target` と `paths` / `paths-ignore` を静的検知して fail-closed で停止する。

### 入力

| 名前 | 型 | 既定 | 説明 |
| --- | --- | --- | --- |
| `allow_bot` | boolean | `true` | 自動生成 PR 用の `bot` トークンを許可する |
| `extra_allowed_harnesses` | string | `""` | 既定の正規トークンに加えて追加許可するトークン（カンマ区切り、例: `copilot`） |
| `runner` | string | `ubuntu-26.04` | 実行するランナー |
| `timeout_minutes` | number | `5` | ジョブのタイムアウト（分） |

## lint-gates.yml

非 Rust ファイル種別を対象とした共通の構文・静的解析ゲート。PR/push 向けの差分検査（`mode: diff`、既定）と、定期監査・手動実行向けの全ファイル検査（`mode: full`）を提供する。該当拡張子のファイルが存在し、かつ有効な項目のみを実行する。

1. **Markdown (`.md`)**: `rumdl check`（OS/アーキテクチャ自動判定で GitHub Releases からバイナリを取得し `.sha256` 検証。リポジトリに `.rumdl.toml` / `.markdownlint.*` があれば自動尊重、不在時は `--disable MD013,MD024`）
2. **Shell (`.sh`)**: `bash -n` + `shellcheck -S warning`（`shellcheck` 不在環境では警告を出して `bash -n` のみ実行）
3. **Python (`.py`)**: `python3` / `python` による `py_compile`（一時ディレクトリ出力により `__pycache__` 非汚染）
4. **JS / MJS (`.js`, `.mjs`)**: `node --check`
5. **GitHub Actions (`.github/workflows/*.yml`, `*.yaml`)**: `actionlint`（OS/アーキテクチャ自動判定で GitHub Releases からバイナリを取得し `checksums.txt` で SHA256 検証）

呼び出し例:

```yaml
permissions:
  contents: read

concurrency:
  group: lint-gates-${{ github.ref }}
  cancel-in-progress: true

jobs:
  lint:
    uses: Seduce0068/workflows/.github/workflows/lint-gates.yml@v1
    with:
      mode: diff
```

### 入力

| 名前 | 型 | 既定 | 説明 |
| --- | --- | --- | --- |
| `mode` | string | `diff` | 実行モード（`diff` または `full`。それ以外は fail-closed で失敗） |
| `base_sha` | string | `""` | `diff` モード時の比較元 SHA（未指定時は自動判定） |
| `head_sha` | string | `""` | `diff` モード時の比較先 SHA（未指定時は `github.sha`） |
| `rumdl_version` | string | `v0.4.2` | 導入する `rumdl` のリリースバージョンタグ |
| `rumdl_args` | string | `""` | `rumdl check` に追記する任意引数（未指定かつ設定ファイル不在時は `--disable MD013,MD024`） |
| `actionlint_version` | string | `v1.7.12` | 導入する `actionlint` のリリースバージョンタグ |
| `enable_markdown` | boolean | `true` | Markdown (`.md`) の `rumdl` 検査を有効にする |
| `enable_shell` | boolean | `true` | Shell (`.sh`) の `bash -n` / `shellcheck` 検査を有効にする |
| `enable_python` | boolean | `true` | Python (`.py`) の `py_compile` 検査を有効にする |
| `enable_js` | boolean | `true` | JS / MJS (`.js`, `.mjs`) の `node --check` 検査を有効にする |
| `enable_actionlint` | boolean | `true` | GitHub Actions ワークフローの `actionlint` 検査を有効にする |
| `runner` | string | `ubuntu-26.04` | 実行するランナー |
| `timeout_minutes` | number | `15` | ジョブのタイムアウト（分） |

### 運用メモ

- `inputs.mode` が `diff` / `full` 以外の値のときは `validate-inputs` ジョブがエラー終了する（fail-closed）。
- `self-test.yml` で YAML / bash 構文・SHA ピン留め・ファイル収集・Python / JS / Shell 回帰テストを実行し、PR 時は `lint-gates-diff` ジョブで自身に対して `rumdl` と `actionlint` を実行する。

## non-rust-script-guard.yml

新規追加された非 Rust スクリプトを検出するラチェット検査ゲート。PR 差分のうち
追加ファイル（`git diff --diff-filter=A --name-only <base>...<head>`）だけを対象にし、
既存ファイルは検査しないため、既存リポジトリへ段階導入できる。

対象拡張子（大文字小文字を無視）: `.py`, `.sh`, `.bash`, `.zsh`, `.bat`, `.cmd`, `.ps1`, `.psm1`

例外はリポジトリ内の `.github/non-rust-allowlist.txt` に記載する。1 行 1 パスで、
`#` から行末までコメントとして無視し、空行も無視する。各行はパスの完全一致またはプレフィックス一致で判定する
（ディレクトリ単位で許可する場合は末尾に `/` を付ける）。Allowlist ファイルが無い場合は例外なしとして判定する。

呼び出し例（[examples/non-rust-script-guard-caller.yml](examples/non-rust-script-guard-caller.yml) も参照）:

```yaml
permissions:
  contents: read

concurrency:
  group: non-rust-script-guard-${{ github.ref }}
  cancel-in-progress: true

jobs:
  non-rust-script-guard:
    if: github.event_name == 'pull_request'
    uses: Seduce0068/workflows/.github/workflows/non-rust-script-guard.yml@v1
```

Allowlist の記述例:

```text
# 意図的に残す既存スクリプト
scripts/legacy/one-off.py

# ディレクトリ配下をまとめて許可（プレフィックス一致）
tools/generated/
```

### 入力

| 名前 | 型 | 既定 | 説明 |
| --- | --- | --- | --- |
| `base_sha` | string | `""` | 比較元 SHA（未指定時は PR base / push before から自動判定） |
| `head_sha` | string | `""` | 比較先 SHA（未指定時は PR head / `github.sha`） |
| `allowlist_path` | string | `.github/non-rust-allowlist.txt` | 例外許可リストのリポジトリ内パス |
| `runner` | string | `""` | 実行するランナー（未指定時は `vars.CI_RUNNER`、それも未設定なら `ubuntu-latest`） |
| `timeout_minutes` | number | `5` | ジョブのタイムアウト（分） |

### 運用メモ

- ランナーは `inputs.runner` → `vars.CI_RUNNER` → `ubuntu-latest` の優先順位で解決する。
  既定を `ubuntu-latest` にしているのは公開リポジトリのセルフホスト前提なし環境との互換のため。
- 比較範囲を特定できない場合（base / head が不正、共通祖先なし等）は fail-closed で失敗する。
- このワークフロー自身は `workflow_call` と `pull_request` で起動でき、提供側リポジトリでは
  新規追加スクリプトの回帰テストを `self-test.yml` で実行する。
- 本リポジトリの `examples/` に呼び出し側ワークフローの例を置いている。

## 公開リポジトリの注意

- このリポジトリは public。シークレット、個人情報、内部 URL を置かない。
- 2026-12-04 に `betterleaks git` と `betterleaks dir` で履歴・作業ツリーを検査し、
  検出 0 を確認した。
- 公開前に、利用例から内部ホスト名・アカウント名・実パスを除く。
- GitHub Actions のログにも秘密を出さない。`set -x` や環境変数の全表示を避ける。

## repo-hygiene.yml

軽量衛生ゲート 6 本（`secret-gates.yml` / `lint-gates.yml` / `pr-harness-guard.yml` / `non-rust-script-guard.yml` / `ci-drift-guard.yml` / `file-size-guard.yml`）を 1 つのエントリポイントに統合した再利用可能ワークフロー（ファサード）。各ゲートは同一コミット内の `./.github/workflows/*.yml` を並列ジョブとして呼び出すため、呼び出し側は 1 箇所の SHA ピン参照に集約できる。

権限・定期実行要件が異なる `security-gates.yml`、および言語固有の `rust-gates.yml` / `release-wf-check.yml` は分離維持している。

呼び出し例:

```yaml
jobs:
  hygiene:
    uses: Seduce0068/workflows/.github/workflows/repo-hygiene.yml@v1
    with:
      lint_mode: diff
```

### 入力（全 22 項目）

| 名前 | 型 | 既定 | 説明 |
| --- | --- | --- | --- |
| `enable_secret_gates` | boolean | `true` | `secret-gates.yml` を有効にする |
| `enable_lint_gates` | boolean | `true` | `lint-gates.yml` を有効にする |
| `enable_pr_harness_guard` | boolean | `true` | `pr-harness-guard.yml`（PR イベント時のみ）を有効にする |
| `enable_non_rust_script_guard` | boolean | `false` | 独立ラチェット型の `non-rust-script-guard.yml` を有効にする |
| `enable_ci_drift_guard` | boolean | `false` | `ci-drift-guard.yml` を有効にする |
| `enable_file_size_guard` | boolean | `false` | 言語非依存の `file-size-guard.yml`（本体/テスト分離・baseline ラチェット）を有効にする |
| `lint_mode` | string | `diff` | `lint-gates.yml` の実行モード（`diff` または `full`） |
| `enable_non_rust_guard_in_lint` | boolean | `true` | `lint-gates.yml` 内蔵の非 Rust スクリプト禁止チェックを有効にする |
| `allow_bot` | boolean | `true` | `pr-harness-guard.yml` で `bot` トークンを許可する |
| `extra_allowed_harnesses` | string | `""` | `pr-harness-guard.yml` で追加許可するトークン（カンマ区切り、例: `copilot`） |
| `non_rust_allowlist_path` | string | `.github/non-rust-allowlist.txt` | `non-rust-script-guard.yml` 用の例外許可リストパス（`enable_non_rust_script_guard: true` 時のみ適用） |
| `allow_ubuntu_latest` | boolean | `false` | `ci-drift-guard.yml` で `runs-on: ubuntu-latest` を許容する |
| `expected_workflows_sha` | string | `""` | `ci-drift-guard.yml` で期待する `Seduce0068/workflows` の 40 桁 SHA（空文字でスキップ） |
| `file_size_extensions` | string | `rs,js,mjs,cjs,ts,tsx,jsx,py,sh,lean` | `file-size-guard.yml` の検査対象拡張子（カンマ区切り） |
| `file_size_warn_bytes` | number | `40000` | `file-size-guard.yml` の本体コード警告しきい値（バイト） |
| `file_size_max_bytes` | number | `50000` | `file-size-guard.yml` の本体コード失敗しきい値（バイト） |
| `file_size_warn_test_bytes` | number | `80000` | `file-size-guard.yml` のテストコード警告しきい値（バイト） |
| `file_size_max_test_bytes` | number | `0` | `file-size-guard.yml` のテストコード失敗しきい値（バイト、`0` で無効） |
| `file_size_baseline_path` | string | `.github/file-size-baseline.tsv` | `file-size-guard.yml` のラチェット baseline TSV パス |
| `file_size_exclude_globs` | string | `*.pb.rs,*.generated.*,*.min.js,*.d.ts,fixtures/**,snapshots/**` | `file-size-guard.yml` の検査除外パターン（カンマ区切り） |
| `runner` | string | `ubuntu-26.04` | 各ゲートで使用する共通ランナー |
| `environment` | string | `""` | `secret-gates.yml` に付与する GitHub Environment 名（任意） |

### Renovate 週次バッチ化（`default.json`）

共有 Renovate プリセット [`default.json`](default.json) では、`Seduce0068/workflows` 向けの SHA ピン更新を `groupName: "seduce0068-workflows"`・`schedule: ["before 6am on monday"]`（`Asia/Tokyo`）・`automerge: true` に集約し、日次の細切れ同期コミットを抑えています。

## ライセンス

`MIT`（[LICENSE](LICENSE) および `tools/wf-check/Cargo.toml` を参照）。なお、再ライセンス前に公開済みのリリース成果物（例: `wf-check-v0.1.0`）は公開当時のライセンス条件がそのまま適用されます。

## サプライチェーン固定方針

- 外部 Action はコミット SHA で固定し、`cargo-audit` や `betterleaks` のように実行時取得するツールもバージョンタグ（例: `cargo-audit@0.23.0`、`v1.10.1`）を明示固定する。

## リポ種別ごとの最小プリセット（Tier A〜C）

新規リポジトリや他社・他環境への導入時は、以下のコピペ用プリセット（`examples/presets/`）から段階的に採用できます。本番運用では `@v1` を 40 桁 commit SHA に固定してください。

| ティア | リポ種別 | プリセット | 含まれるゲート |
| --- | --- | --- | --- |
| Tier A（最小） | ドキュメント・設定中心 | [`examples/presets/docs-only.yml`](examples/presets/docs-only.yml) | `repo-hygiene`（`secret-gates` + `lint-gates`） |
| Tier B（標準） | 公開テンプレート・共有基盤 | [`examples/presets/template-repo.yml`](examples/presets/template-repo.yml) | `repo-hygiene`（+ `pr-harness-guard`） + `security-gates` |
| Tier C（フル） | Rust CLI / ライブラリ | [`examples/presets/rust-cli.yml`](examples/presets/rust-cli.yml) | Tier B + `rust-gates` (`audit: true`) |

## CI 非依存のローカル等価コマンド対応表

GitHub Actions 以外の CI（GitLab CI / Azure DevOps 等）やローカル検証（`pre-push` フック等）で同等のゲートを再現する場合の対応表です。

| ワークフロー | ローカル等価コマンド例 |
| --- | --- |
| `rust-gates.yml` | `cargo fmt --all -- --check && cargo check --all-targets --locked && cargo test --all-targets --locked && cargo clippy --all-targets --locked -- -D warnings -D clippy::undocumented_unsafe_blocks`（必要に応じて `cargo audit`） |
| `secret-gates.yml` | `betterleaks git --no-banner --redact --exit-code 1 . && betterleaks dir --no-banner --redact --exit-code 1 .` |
| `security-gates.yml` | `git diff` に対する PII / 内部ドメイン正規表現チェック・`betterleaks` 差分スキャン・画像 OCR 検査、および `git log --format='%H %ae %ce'` の author/committer noreply メール確認 |
| `lint-gates.yml` | `rumdl check .`（`.md`）、`bash -n` + `shellcheck -S warning`（`.sh`）、`python3 -m py_compile`（`.py`）、`node --check`（`.js`/`.mjs`）、`actionlint`（`.github/workflows/*.yml`） |
| `pr-harness-guard.yml` | PR 本文に独立行 `Author-Harness: <harness>` があること、および作成ハーネス自身が承認・マージしないことのレビュー確認 |
| `non-rust-script-guard.yml` | `git diff --diff-filter=A --name-only <base>...<head>` で追加ファイルを列挙し、`.py`/`.sh`/`.bash`/`.zsh`/`.bat`/`.cmd`/`.ps1`/`.psm1` が `.github/non-rust-allowlist.txt` に一致しない場合に失敗させる |
