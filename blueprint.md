# Blueprint: `nvim_vblist_client`

独自の垂直タブバー（Vertical Buffer List）を搭載した Neovim TUI クライアントの設計書。

---

## 1. プロジェクトの目的・背景

- Neovim には成熟した垂直タブバープラグインが存在しない。
- Neovim 内部のプラグインとして垂直タブバーを実装すると、ウィンドウ管理・バッファ管理が煩雑になり、他プラグインや既存機能との競合が発生しやすい。
- そのため、**Neovim の画面を外側からラップする独自 TUI クライアント**を作成し、左側面（Neovim のウィンドウ管理外）に垂直タブバーを常設・RPC 同期させる。

---

## 2. 要件・設計方針

| 項目 | 決定内容 |
| :--- | :--- |
| **対応OS** | クロスプラットフォーム（最低限 Linux / macOS 対応） |
| **アプリ形態** | 既存ターミナル上で動作する TUI ラッパー |
| **Neovimホスト方式** | `nvim --embed` + Neovim UI プロトコル（`ext_linegrid = true`, `ext_tabline = true`、その他 `ext_*` は `false`） |
| **実装言語・スタック** | Rust（`crossterm` + `ratatui` + `tokio` + msgpack-rpc / `rmpv`） |
| **垂直タブバー構造** | Tabpage ごとにその Tabpage に属する通常バッファを紐づけてツリー表示（Chrome の垂直タブバー方式）。ウィンドウに表示中でないバッファも同一 Tabpage の通常アイテムとして保持。`buflisted == false` / `buftype != ""` / Neo-tree 等のプラグイン系バッファは自動除外 |
| **表示情報** | ファイル名（同名重複時は親ディレクトリ補完）、変更マーク (`●`)、Nerd Font アイコン、LSP 診断数（Error/Warn）、Git 変更状態 |
| **操作方式** | マウス操作（クリック切替・中クリック/×で閉じる・ドラッグ並替＆タブ間移動・スクロール・境界ドラッグ幅変更）＋ Neovim 側 RPC コマンド連携（`:SidebarFocus` 等を `init.lua` から自由にキーバインド可能）。サイドバーフォーカス時は `j/k/J/K/Enter/d/Esc` で操作 |
| **順序変更・永続化** | クライアント側で Tabpage ごとのバッファ所属・表示順序を管理（Neovim のウィンドウ分割レイアウトは壊さない）。タブページの並べ替えのみ `:tabmove` と同期。v1 はセッション内メモリ保持（cwd 単位の永続化は将来拡張） |
| **外部連携** | プラグイン非依存。LSP 診断は Neovim 標準 API (`vim.diagnostic.get()`)、Git 状態は Rust 側で非同期 `git status --porcelain` を実行 |
| **テーマ・設定** | 配色はデフォルトで Neovim カラースキームに自動追従（`colors.source = "nvim"`、`bridge.lua` の `sidebar:colors` 通知経由）。`~/.config/nvim_vblist_client/config.toml` で任意のキーのみ個別上書き、または `source = "config"` による手動固定が可能。Neovim 側 `NvimVblist*` ハイライトグループによる上書きにも対応 |
| **CLI起動仕様** | `nvim_vblist_client [nvim引数...]` で `nvim --embed` に引数を透過パススルー（子プロセスへ環境変数 `NVIM_VBLIST_CLIENT=1` を付与） |

---

## 3. 全体アーキテクチャ

```mermaid
flowchart LR
    Term["Host Terminal (crossterm)"] -->|Key / Mouse / Resize| Router["Event Loop & Input Router (tokio)"]
    Router -->|Terminal Draw| Renderer["TUI Renderer (ratatui)"]
    Renderer --> Term

    subgraph Client["Rust TUI Client"]
        Router
        Renderer
        State["AppState (Grid / SidebarTree / CustomOrder / Focus)"]
        Config["TOML Config (Colors / Width / Icons)"]
        Git["Async Git Worker (git status --porcelain)"]
        Rpc["msgpack-rpc Transport (stdio)"]
    end

    Router -->|Focus=Sidebar| State
    Router -->|Focus=Neovim: nvim_input / nvim_input_mouse| Rpc
    Rpc -->|redraw: grid_line / hl_attr / mode_info| State
    Rpc -->|rpcnotify: sidebar:* events| State
    Git -->|File Git Status Map| State
    Config --> Renderer
    State --> Renderer

    Rpc <-->|stdin / stdout| Nvim["nvim --embed"]
    subgraph NvimSide["Neovim Process"]
        Nvim
        Bridge["Injected Lua Bridge (autocmds + :Sidebar* commands)"]
    end
```

---

## 4. ディレクトリ・モジュール構成

```text
src/
├── main.rs              # CLI引数パース、パニック/シグナル時の端末復元フック、tokio起動
├── config.rs            # ~/.config/nvim_vblist_client/config.toml 読み込み・デフォルト値・色定義
├── app.rs               # メインイベントループ（crossterm / RPC / Git の tokio::select!）
├── input/
│   ├── mod.rs           # フォーカス別入力ルーター（Neovim転送 vs サイドバー操作）
│   ├── keymap.rs        # crossterm KeyEvent → Neovimキー表記 (<C-a>, <M-j> 等) 変換
│   └── mouse.rs         # マウス座標判定（サイドバー / 境界リサイズ / Neovimオフセット変換 / D&D状態）
├── nvim/
│   ├── mod.rs           # `nvim --embed` 子プロセス起動・終了管理
│   ├── rpc.rs           # msgpack-rpc エンコード/デコード・Request/Response/Notify 管理
│   ├── grid.rs          # ext_linegrid 状態管理（セル配列、hl_attr テーブル、カーソル位置・形状）
│   └── bridge.lua       # 起動時に nvim_exec_lua で注入する軽量Luaスクリプト
├── sidebar/
│   ├── mod.rs           # サイドバー状態（選択カーソル、スクロール位置、開閉状態、幅、表示トグル、Gitキャッシュ）
│   ├── model.rs         # Tabpage / Buffer ツリー構造、カスタム順序管理、重複ファイル名の親パス補完
│   ├── icons.rs         # ファイル名・拡張子・filetype からの Nerd Font アイコン解決（config.toml 個別上書き対応）
│   └── git.rs           # 非同期 `git status --porcelain=v1 -z -uall` 実行・デバウンス・キャッシュ
└── ui/
    ├── mod.rs           # 全体レイアウト（左: サイドバー | 境界線 | 右: Neovimグリッド）
    ├── sidebar_view.rs  # ratatui によるツリー・アイコン・LSP・Gitステータス描画
    └── nvim_view.rs     # grid.rs のセルバッファを ratatui Buffer へ高速転写
```

---

## 5. 主要サブシステム設計

### 5.1 Neovim UIプロトコル（`ext_linegrid` + `ext_tabline`）
- 起動時に `nvim_ui_attach(nvim_cols, rows, { ext_linegrid = true, ext_tabline = true })` を実行。
- `ext_tabline = true` により Neovim 標準の上部タブラインを自動で非表示にする。
- `ext_cmdline` / `ext_popupmenu` / `ext_messages` / `ext_multigrid` は `false` とし、コマンドライン・補完・フローティングウィンドウ等は Neovim 側のグリッド描画に委譲する。
- 処理する主な `redraw` イベント：
  - `grid_resize`, `grid_clear`, `grid_line`, `grid_scroll`, `grid_cursor_goto`
  - `hl_attr_define`, `default_colors_set`
  - `mode_info_set`, `mode_change`（端末カーソル形状同期用）
  - `flush`（描画フレーム確定トリガ）

### 5.2 起動時注入 Lua ブリッジ（`src/nvim/bridge.lua`）
外部プラグイン不要で動作させるため、起動時に `nvim_exec_lua` で最小限の Lua コードを注入する。
- **状態プッシュ（イベント駆動）**:
  - `BufAdd`, `BufDelete`, `BufWipeout`, `BufEnter`, `BufModifiedSet`, `BufFilePost`, `WinEnter`, `WinNew`, `WinClosed`, `TabNew`, `TabClosed`, `TabEnter`, `DiagnosticChanged` をフック。
  - デバウンス（16〜30ms）後に全 Tabpage→Window→Buffer 構造および全 `buflisted` バッファ情報（パス・modified・readonly・filetype・LSP診断数）を `vim.rpcnotify(chan, "sidebar:state", payload)` で送信。
  - `BufWritePost`, `FocusGained`, `DirChanged` で `sidebar:git_refresh` を通知し、Rust 側の非同期 Git ワーカーを起動。
  - `ColorScheme`, `UIEnter`, `VimEnter`, `OptionSet`（`background`, `termguicolors`）をフックし、デバウンス（30ms）後に `vim.api.nvim_get_hl` で解決した意味的ハイライト色（RGB / 256色インデックス / 透過 `reset`、`NvimVblist*` 専用グループ優先、`reverse` 反転・同色回避フォールバック対応）を `vim.rpcnotify(chan, "sidebar:colors", payload)` で送信。
- **Neovim 側ユーザーコマンド**:
  - `:SidebarToggle`, `:SidebarFocus`, `:SidebarFocusNvim`, `:SidebarNext`, `:SidebarPrev`, `:SidebarMoveUp`, `:SidebarMoveDown`
  - 実行時は `vim.rpcnotify(chan, "sidebar:cmd", ...)` を送信するのみ。ユーザーは `init.lua` から自由にキーマップ可能。

### 5.3 ツリー構造とカスタム順序管理（`src/sidebar/model.rs`）
- **プラグイン・特殊バッファの除外**: `bridge.lua` で `buflisted == true` かつ `buftype == ""` かつ既知のプラグイン系 `filetype`（`neo-tree`, `NvimTree`, `qf`, `help`, `TelescopePrompt`, `Trouble` 等）以外のみを収集。
- **Tabpage 層**: Tabpage ID の表示順を管理。サイドバーで並べ替えた際は `:tabmove` を Neovim へ発行して同期する。
- **Tabpage 単位のバッファ層（Chrome 垂直タブバー方式）**: 各 Tabpage ごとに所属する `buf_id` の表示順リスト（`tab_buffers`）をクライアント側で保持。その Tabpage で開かれたバッファは別ファイルへ切り替えた後も同じ Tabpage 配下に残り続け、同一 Tabpage 内の並べ替えや別 Tabpage へのドラッグ移動が可能。選択時は既に表示中のウィンドウがあればフォーカス移動、なければ通常エディタウィンドウで開く。

### 5.4 入力ルーティング & マウス座標変換
- **キーボード**:
  - 端末が Kitty Keyboard Protocol に対応している場合、起動時に `PushKeyboardEnhancementFlags(DISAMBIGUATE_ESCAPE_CODES)` を有効化し（終了・パニック時に復元）、`Ctrl+Shift+<key>` 等を識別可能にする。
  - `Focus == Neovim`: `crossterm::event::KeyEvent` を Neovim キー表記へ変換して `nvim_input` 送信。
  - `Focus == Sidebar`: `j`/`k`（移動）、`J`/`K`（並べ替え）、`Enter`（切替＋Neovimへフォーカス戻し）、`d`/`x`（タブ/バッファ閉じ）、`Esc`/`q`（Neovimへフォーカス戻し）。
- **マウス**:
  - `col < sidebar_width`: サイドバー操作（左クリック切替、中クリック閉じ、ドラッグ並替、ホイールスクロール）。
  - `col == sidebar_width`: 境界ドラッグで `sidebar_width` をリサイズし `nvim_ui_try_resize` を発行。
  - `col > sidebar_width`: `nvim_col = col - (sidebar_width + 1)` に変換して `nvim_input_mouse` へ転送。

### 5.5 TOML 設定ファイル（`~/.config/nvim_vblist_client/config.toml`）
- 色の解決優先順位（`source = "nvim"` 時）: `config.toml` で明示指定した色 ＞ Neovim カラースキームから自動取得した色 ＞ 組み込みデフォルト（Catppuccin Mocha）。
- 値には `#RRGGBB` に加え、端末デフォルト/透過背景用の `"reset"` も指定可能。
- アイコンは `[icons.filename.<name>]` / `[icons.ext.<ext>]` / `[icons.filetype.<ft>]` / `[icons.default]` で `glyph`・`color` を個別上書き可能（優先順位: `filename` ＞ `ext` ＞ `filetype` ＞ 組み込みデフォルト ＞ `default`）。`glyph` のみ・`color` のみの部分上書きや、`color = "reset"`（行文字色に追従）にも対応。

```toml
[sidebar]
width = 28
min_width = 16
max_width = 60
visible_on_start = true
show_icons = true
show_git_status = true
show_diagnostics = true

[colors]
# "nvim"（デフォルト: Neovim カラースキームに自動追従）または "config"（手動固定）
source = "nvim"
# 以下は必要に応じて個別上書き可能（未指定時は Neovim または組み込みデフォルトを使用）
# background = "#1e1e2e"
# border = "#45475a"
# tab_header_fg = "#89b4fa"
# active_bg = "#313244"
# active_fg = "#cdd6f4"
# inactive_fg = "#a6adc8"
# modified_fg = "#f9e2af"
# diag_error = "#f38ba8"
# diag_warn = "#fab387"
# git_modified = "#f9e2af"
# git_added = "#a6e3a1"
# git_untracked = "#94e2d5"

# ファイルアイコン・色の個別カスタマイズ（任意）
# [icons.ext.h]
# glyph = ""
# color = "#cba6f7"
# [icons.ext.cpp]
# color = "#89b4fa"
# [icons.filename."Makefile"]
# color = "#fab387"
# [icons.filetype.python]
# color = "#a6e3a1"
# [icons.default]
# glyph = ""
# color = "reset"
```

---

## 6. 実装上の注意点

1. **全角文字（CJK）と `grid_line` の継続セル**: 2カラム幅文字の直後に送られる空文字列 `""` セルを適切にスキップし、描画崩れを防ぐ。
2. **端末カーソル形状の同期**: `mode_info_set` / `mode_change` の `cursor_shape` を `crossterm::cursor::SetCursorStyle` に変換して出力する。
3. **端末状態の安全な復元**: パニックフックおよびシグナルハンドラ（`SIGINT` / `SIGTERM`）で必ず Raw mode・Alternate Screen・Mouse Capture を解除する。
4. **リサイズのデバウンス**: ウィンドウリサイズ・境界ドラッグ中の `nvim_ui_try_resize` 連打を抑止し、最新サイズのみ送信する。

---

## 7. 実装ロードマップ

- **Phase 1（最小動作プロトタイプ）**: Cargo プロジェクト初期化、`nvim --embed` 起動、`ext_linegrid` 描画、キーボード入力転送、リサイズ・安全な終了処理
- **Phase 2（垂直タブバー基盤）**: `bridge.lua` 注入、Tabpage→Window + Hidden Buffers ツリー表示、TOML 設定読み込み
- **Phase 3（インタラクション）**: マウス切替・境界リサイズ・ドラッグ＆ドロップ並べ替え、`:Sidebar*` コマンド＆キーボード操作、`tabmove` 同期
- **Phase 4（リッチ表示・仕上げ）**: LSP 診断カウント、Rust 非同期 Git ステータス、Nerd Font アイコン、重複ファイル名の親ディレクトリ補完
