# Progress: `nvim_vblist_client`

開発の進捗状況と対応履歴を記録するファイル。

---

## 現在のフェーズ

- **Phase 0: 設計・ドキュメント整備** — 完了
- **Phase 1: 最小動作プロトタイプ** — 完了
- **Phase 2: 垂直タブバー基盤** — 完了
- **Phase 3: インタラクション** — 完了
- **Phase 4: リッチ表示・仕上げ** — 完了

---

## タスクチェックリスト

### Phase 0: 設計・ドキュメント整備
- [x] 要件ヒアリング・アーキテクチャ決定
- [x] `blueprint.md` 作成
- [x] `progress.md` 作成
- [x] `GEMINI.md` 作成

### Phase 1: 最小動作プロトタイプ
- [x] Cargo プロジェクト初期化・依存クレート設定（`crossterm`, `ratatui`, `tokio`, `rmpv`, `anyhow`, `futures`）
- [x] `nvim --embed` 子プロセス起動と msgpack-rpc 通信基盤（stdio）実装
- [x] `ext_linegrid` + `ext_tabline` UI アタッチとグリッド描画（CJK全角文字・カーソル形状同期含む）
- [x] キーボード入力の `nvim_input` 転送
- [x] 端末リサイズ対応・パニック/終了時の端末状態復元

### Phase 2: 垂直タブバー基盤
- [x] `config.rs` 実装（TOML設定ファイル読み込み・デフォルト値）
- [x] `bridge.lua` 実装および起動時注入（状態スナップショット通知・デバウンス）
- [x] `sidebar/model.rs` 実装（Tabpage→Window ツリー＋Hidden Buffers 抽出・カスタム順序管理）
- [x] 左サイドバー＋境界線＋右Neovimグリッドのレイアウト描画

### Phase 3: インタラクション
- [x] マウスイベント処理（クリック切替、中クリック/×で閉じる、ホイールスクロール）
- [x] 境界ドラッグによるサイドバー幅リサイズ（`nvim_ui_try_resize` デバウンス付き）
- [x] マウス座標変換による Neovim 側 `nvim_input_mouse` 転送
- [x] ドラッグ＆ドロップによる順序変更（Tabpage は `:tabmove` 同期、Window/Hidden Buffers はクライアント側順序管理）
- [x] Neovim 側 `:Sidebar*` コマンド連携とサイドバーフォーカス時のキーボード操作（`j/k/J/K/Enter/d/Esc`）

### Phase 4: リッチ表示・仕上げ
- [x] LSP 診断カウント（Error / Warn）の表示
- [x] Rust 非同期 Git ワーカー実装（`git status --porcelain` デバウンス・キャッシュ・状態表示）
- [x] Nerd Font アイコン対応
- [x] 重複ファイル名の親ディレクトリパス補完表示

### 追加機能・改善
- [x] Neovim カラースキーム自動追従（`sidebar:colors` RPC 同期、`colors.source = "nvim"` デフォルト、`config.toml` 個別上書き、`NvimVblist*` ハイライトグループ対応）
- [x] C/C++/ヘッダ用デフォルトアイコン改善（`.h`/`.hpp` を紫の `H` アイコンに分離、`.cpp` を青・`.c` を水色に調整）＆ `config.toml` の `[icons]` 個別カスタマイズ対応

---

## 対応履歴（Changelog）

### 2026-12-01
- **設計完了**: 要件定義およびアプリケーション構成（Rust + `ratatui` + `crossterm` + `tokio` + `nvim --embed` UI プロトコル）を確定。
- **ドキュメント作成**: `blueprint.md`、`progress.md`、`GEMINI.md` を作成。
- **Phase 1 実装完了**:
  - `Cargo.toml` / `.gitignore` を初期化し、Phase 1 依存クレートを設定。
  - `src/nvim/rpc.rs`（stdio 上の非同期 msgpack-rpc リーダー/ライター）、`src/nvim/grid.rs`（`ext_linegrid` 状態管理・`hl_attr_define`・`default_colors_set`・`mode_info_set` / `mode_change`・CJK 継続セル対応）、`src/nvim/mod.rs`（`nvim --embed` 子プロセス管理・`nvim_ui_attach` / `nvim_ui_try_resize` / `nvim_input`）を実装。
  - `src/input/keymap.rs` / `src/input/mod.rs`（`crossterm::event::KeyEvent` → Neovim キー表記変換・フォーカスルーティング基盤）を実装。
  - `src/ui/nvim_view.rs` / `src/ui/mod.rs`（`ratatui` Buffer 転写・CJK 継続セル `set_skip(true)` 対応・カーソル位置/形状同期）を実装。
  - `src/app.rs` / `src/main.rs`（`tokio::select!` メインループ・20ms リサイズデバウンス・Bracketed Paste 対応・パニックフック/RAII ガード/シグナルによる端末状態復元・CLI 引数透過パススルー）を実装。
  - ユニットテストおよび実 `nvim --embed --clean` を用いた統合テスト（UI アタッチ・CJK 入力・リサイズ・`:q!` 終了）と `cargo clippy --all-targets -- -D warnings` の全パスを確認。
- **運用ルール追記**: `GEMINI.md` に「実装完了後の commit / push」ルールを追加。
- **Phase 2 実装完了**:
  - `Cargo.toml` に `serde`, `toml`, `unicode-width` を追加。
  - `src/config.rs` を実装（`$XDG_CONFIG_HOME` / `~/.config/nvim_vblist_client/config.toml` 読み込み、デフォルト値、幅クランプ、`#RRGGBB` テーマ色変換）。
  - `src/nvim/bridge.lua` と `NvimSession::inject_bridge()` を実装（`nvim_get_api_info` によるチャンネル ID 取得、`nvim_exec_lua` 注入、20ms デバウンス付き `sidebar:state` 通知、`sidebar:git_refresh` フック、`:Sidebar*` ユーザーコマンド登録）。
  - `src/sidebar/model.rs` / `src/sidebar/mod.rs` を実装（Tabpage→Window ツリー、Hidden Buffers 自動抽出、クライアント側カスタム順序マージ、サイドバー有効幅・Neovim 領域幅計算）。
  - `src/ui/sidebar_view.rs` / `src/ui/mod.rs` / `src/app.rs` を更新し、左サイドバー＋1列境界線＋右 Neovim グリッド（カーソルオフセット・リサイズ連携・`:SidebarToggle` 応答）を実装。
  - 全 12 テスト（`bridge.lua` 注入による実 Neovim 2タブ3ウィンドウ＋Hidden Buffer＋`:SidebarToggle` 統合テスト含む）および `cargo clippy --all-targets -- -D warnings` のパスを確認。
- **Phase 3 実装完了 & `README.md` 作成**:
  - `src/main.rs` で `EnableMouseCapture` / `DisableMouseCapture` を有効化（パニック・終了時の復元含む）。
  - `src/input/mouse.rs` を新設し、サイドバー（左クリック切替・右端 `×` クリック閉じ・中クリック閉じ・ホイールスクロール・ドラッグ＆ドロップ）、境界線ドラッグリサイズ、Neovim 側 `nvim_input_mouse` 座標変換を実装。
  - `src/input/mod.rs` にサイドバーフォーカス時のキーボードルーティング（`j/k/↓/↑`, `J/K`, `Enter`, `d/x`, `Esc/q`）を実装。
  - `src/sidebar/model.rs` / `src/sidebar/mod.rs` に選択・スクロール・幅リサイズ・巡回切替・ステップ/D&D 順序変更ロジックを追加。
  - `src/nvim/mod.rs` / `src/nvim/bridge.lua` に `input_mouse`, `select_tab/window/buffer`, `close_tab/window/buffer`, `move_tab`（`:tabmove` 同期＋即時状態再送）を追加。
  - `src/ui/sidebar_view.rs` / `src/ui/mod.rs` / `src/app.rs` を更新し、フォーカス時の選択ハイライト・境界線強調・D&D プレビュー・右端 `×` 表示・全 `:Sidebar*` コマンド連携を実装。
  - `README.md` を作成し、プロジェクト概要・特徴・インストール方法・操作方法・設定例を記載。
  - 全 18 テスト（実 Neovim での `:tabmove` 同期・切替・閉じ・マウス転送統合テスト含む）および `cargo clippy --all-targets -- -D warnings` のパスを確認。
- **実機フィードバック対応（Ctrl+Shift 送信修正・プラグインバッファ除外・Tabpage 単位バッファリスト化）**:
  - `src/main.rs` に Kitty Keyboard Protocol（`PushKeyboardEnhancementFlags(DISAMBIGUATE_ESCAPE_CODES)` / `PopKeyboardEnhancementFlags`）を追加し、`src/input/keymap.rs` の `Ctrl+Shift` / `Alt+Shift` 表記変換を全キー種別（英字・大文字・数字・記号・Space）に対応。
  - `src/nvim/bridge.lua` に `is_user_buffer` フィルタを導入し、`buflisted == false` / `buftype != ""` / Neo-tree 等のプラグイン系バッファを除外。
  - `src/sidebar/model.rs` / `src/sidebar/mod.rs` / `src/ui/sidebar_view.rs` / `src/nvim/mod.rs` / `src/app.rs` を刷新し、`Hidden Buffers` セクションを廃止して Tabpage ごとに所属バッファを保持する Chrome 垂直タブバー方式へ変更（タブ内並べ替え・タブ間ドラッグ移動・エディタペインを潰さないバッファ切替・安全クローズ対応）。
  - `blueprint.md` / `README.md` を最新仕様へ更新し、全 18 テストおよび `cargo clippy --all-targets -- -D warnings` のパスを確認。
- **Phase 4 実装完了**:
  - `src/sidebar/icons.rs` を新設し、ファイル名・拡張子・Neovim `filetype` から Nerd Font アイコンと推奨アクセント色を解決する仕組みを実装。
  - `src/sidebar/git.rs` を新設し、`tokio::process::Command` による非同期・150ms デバウンス付き `git rev-parse --show-toplevel` / `git status --porcelain=v1 -z -uall` ワーカー（差分キャッシュ・symlink 正規化パス照合対応）を実装。
  - `src/sidebar/model.rs` に重複 basename を最小限の親ディレクトリパスで識別する `display_labels()`（例: `ui/mod.rs`, `sidebar/mod.rs`）を実装。
  - `src/sidebar/mod.rs` / `src/config.rs` / `src/app.rs` を更新し、`show_icons` / `show_git_status` / `show_diagnostics` 設定および `diag_*` / `git_*` テーマ色を有効化、初回 `cwd` 取得・`DirChanged`・`sidebar:git_refresh` に連動して非同期 Git ステータスを更新するよう統合。
  - `src/ui/sidebar_view.rs` を更新し、Nerd Font アイコン・控えめ色での親ディレクトリ補完・右寄せ優先度付きバッジ（LSP 診断 `E`/`W`・Git 状態 `M`/`A`/`?`・未保存 `●`・閉じる `×`）の描画を実装。
  - `blueprint.md` / `README.md` を最新仕様へ更新し、全 24 テスト（実 Git リポジトリ照会テストおよび実 Neovim での `vim.diagnostic.set` 通知・`sidebar:git_refresh` 統合テスト含む）および `cargo clippy --all-targets -- -D warnings` のパスを確認。
- **環境変数 `NVIM_VBLIST_CLIENT=1` の付与**:
  - `src/nvim/mod.rs` の `NvimSession::spawn` で `nvim --embed` 子プロセスへ `NVIM_VBLIST_CLIENT=1` を設定し、`init.lua` 内から `vim.env.NVIM_VBLIST_CLIENT == "1"` で通常 `nvim` との分岐ができるように対応（統合テスト・`blueprint.md`・`README.md` 更新済み）。

### 2026-12-02
- **Neovim カラースキーム自動追従機能を実装**:
  - `src/nvim/bridge.lua` に `collect_colors()` / `emit_colors()` / `schedule_colors()` を追加し、注入直後および `ColorScheme` / `UIEnter` / `VimEnter` / `OptionSet`（`background`, `termguicolors`）イベントで 30ms デバウンス後に `sidebar:colors` RPC 通知を送信するよう実装（`vim.api.nvim_get_hl` のフォールバックチェーン、`NvimVblist*` 専用ハイライトグループ優先、`reverse` 反転、透過背景 `reset`、非 TrueColor 環境の 256 色インデックス、`active_bg == background` 回避対応）。
  - `src/config.rs` に `ColorSource`（デフォルト `nvim` / 手動固定 `config`）、`Option<String>` ベースの `ColorConfig`、`NvimColorPalette::from_rpc_value()`、`ColorConfig::resolve_theme()`（優先順位: `config.toml` 明示指定 ＞ Neovim 取得色 ＞ 組み込みデフォルト）、`"reset"` キーワード対応を追加。
  - `src/app.rs` で `sidebar:colors` RPC 通知を受信した際に `ThemeColors` を動的更新して再描画するよう統合。
  - `blueprint.md` / `README.md` を最新仕様へ更新し、全 27 テスト（実 Neovim v0.9.5 での `ColorScheme` / `OptionSet` / `NvimVblist*` / フォールバック統合テスト含む）および `cargo clippy --all-targets -- -D warnings` のパスを確認。
- **C/C++/ヘッダ用アイコン改善 ＆ `config.toml` アイコンカスタマイズ機能を実装**:
  - `src/sidebar/icons.rs` の組み込みデフォルトを見直し、`.h` / `.hh` / `.hpp` / `.hxx` を `nf-fa-h_square` (`\u{f0fd}`)＋紫 (`#cba6f7`)、`.cc` / `.cpp` / `.cxx` を `nf-custom-cpp` (`\u{e61d}`)＋青 (`#89b4fa`)、`.c` を `nf-custom-c` (`\u{e61e}`)＋水色 (`#74c7ec`) に分離・調整。
  - `src/config.rs` に `IconConfig` / `IconOverrideConfig`（`[icons.default]`, `[icons.ext.*]`, `[icons.filename.*]`, `[icons.filetype.*]`）を追加。
  - `src/sidebar/icons.rs` に `IconResolver` を実装し、ファイル名・拡張子（先頭ドット・大文字小文字を正規化）・filetype・デフォルトに対する `glyph` / `color` の部分上書き・フル上書き・`color = "reset"`（行文字色追従）に対応。
  - `src/sidebar/mod.rs` / `src/app.rs` / `src/ui/sidebar_view.rs` を更新して `IconResolver` を描画パイプラインへ統合。
  - `blueprint.md` / `README.md` を最新仕様へ更新し、全 30 テストおよび `cargo clippy --all-targets -- -D warnings` のパスを確認。
