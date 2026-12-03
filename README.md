# `nvim_vblist_client`

Neovim の画面を外側からラップし、左側面に**独自の垂直タブバー（Vertical Buffer List）**を常設するクロスプラットフォーム TUI クライアントです。

Neovim 内部のウィンドウ管理システムとは独立してサイドバーを描画・同期するため、ウィンドウ分割レイアウトや他プラグインとの競合を避けながら、直感的なタブ・ウィンドウ・バッファ管理を行えます。

---

## 主な特徴

- **外部 TUI ラッパー方式（プラグイン非依存）**
  - `nvim --embed` + Neovim UI プロトコル（`ext_linegrid`, `ext_tabline`）で Neovim をホストします。
  - Neovim 側への外部プラグイン導入は不要で、起動時に軽量な Lua ブリッジを自動注入して状態をリアルタイム同期します。
- **Tabpage 単位のバッファリスト（Chrome 垂直タブバー方式）**
  - 各 Tabpage ごとにその Tabpage に属するバッファを紐づけて一覧表示します。別のファイルに切り替えても、開いていたバッファは同じ Tabpage のリストにそのまま残ります。
  - `buflisted == false` や `buftype != ""`、Neo-tree / NvimTree / Telescope / Trouble / Quickfix などのプラグイン系特殊バッファは自動で非表示にします。
  - 未保存の変更マーク（`●`）、Nerd Font ファイルアイコン、LSP 診断カウント（`E`/`W`）、Git 変更状態（`M`/`A`/`?`）を表示します。
  - 同名ファイル（例: `ui/mod.rs` と `sidebar/mod.rs`）が開かれている場合は、識別できる最小限の親ディレクトリパスを自動で補完表示します。
- **マウス ＆ キーボード操作**
  - 左クリックで切替、中クリックまたは行右端の `×` で閉じる、ホイールスクロールに対応。
  - 境界線のドラッグによるサイドバー幅リサイズ（デバウンス付き）。
  - ドラッグ＆ドロップによる順序変更（タブページは `:tabmove` と同期、バッファは同一タブ内の並べ替えや別タブへの移動が可能）。
  - Neovim 側ユーザーコマンド（`:SidebarFocus` 等）からサイドバーを操作でき、`init.lua` で自由にキーバインド可能。
  - Kitty Keyboard Protocol 対応端末では `Ctrl+Shift+<key>` 等の修飾キーも Neovim へそのまま透過送信します。
- **Neovim カラースキーム自動追従 ＆ TOML カスタマイズ**
  - デフォルトで Neovim のアクティブなカラースキーム（`:colorscheme` / `background` / `termguicolors` / 透過背景）に自動追従します。
  - `~/.config/nvim_vblist_client/config.toml` で任意の項目のみ個別上書きしたり、`colors.source = "config"` で手動配色に固定したりできます。Neovim 側の `NvimVblist*` ハイライトグループによる上書きにも対応しています。

---

## 動作要件

- **OS**: Linux / macOS
- **Neovim**: `0.9` 以上（`nvim` が `PATH` に通っていること）
- **Rust / Cargo**: ビルド時に必要（Rust 2024 edition 対応版、例: Rust 1.85+）

---

## インストール方法

### 1. `cargo install` で GitHub から直接インストール（推奨）

```bash
cargo install --git https://github.com/caffeine0coffee/nvim_vblist_client
```

### 2. ソースコードをクローンしてビルド・インストール

```bash
git clone https://github.com/caffeine0coffee/nvim_vblist_client.git
cd nvim_vblist_client
cargo install --path .
```

リリースバイナリのみビルドする場合は以下を実行します（`target/release/nvim_vblist_client` が生成されます）：

```bash
cargo build --release
```

---

## 使い方

通常の `nvim` と同じように引数を渡して起動します。引数はそのまま `nvim --embed` にパススルーされます。

```bash
nvim_vblist_client
nvim_vblist_client path/to/file.rs
nvim_vblist_client -O file1.rs file2.rs
```

---

## 操作方法

### マウス操作

| 領域 | 操作 | 動作 |
| :--- | :--- | :--- |
| サイドバー行 | 左クリック | タブ / バッファへ切替（Neovim にフォーカス戻し） |
| サイドバー行 | 中クリック / 右端 `×` クリック | タブ / バッファを閉じる |
| サイドバー行 | 左ドラッグ＆ドロップ | タブ内での並べ替え / 別タブへの移動（タブは `:tabmove` と同期） |
| サイドバー領域 | ホイール上下 | サイドバーをスクロール |
| 境界線 (`│`) | 左ドラッグ | サイドバー幅をリサイズ |
| Neovim 領域 | クリック / ドラッグ / ホイール | 座標変換して Neovim へそのまま転送 |

### Neovim 側コマンド（`init.lua` からキーマップ可能）

起動時に以下のユーザーコマンドが自動登録されます。

| コマンド | 動作 |
| :--- | :--- |
| `:SidebarToggle` | サイドバーの表示 / 非表示を切替 |
| `:SidebarFocus` | サイドバーにキーボードフォーカスを移動（非表示なら開く） |
| `:SidebarFocusNvim` | Neovim 側へフォーカスを戻す |
| `:SidebarNext` | 次のバッファへ切替 |
| `:SidebarPrev` | 前のバッファへ切替 |
| `:SidebarMoveUp` | アクティブ（または選択中）の項目を1つ上へ並べ替え |
| `:SidebarMoveDown` | アクティブ（または選択中）の項目を1つ下へ並べ替え |

**`init.lua` でのキーマップ例（通常 `nvim` との分岐）：**

`nvim_vblist_client` 経由で起動された Neovim には環境変数 `NVIM_VBLIST_CLIENT=1` が自動設定されるため、`init.lua` 内で安全に分岐できます。

```lua
if vim.env.NVIM_VBLIST_CLIENT == "1" then
  vim.keymap.set("n", "<leader>e", "<cmd>SidebarToggle<CR>", { desc = "Toggle vertical buffer list" })
  vim.keymap.set("n", "<leader>b", "<cmd>SidebarFocus<CR>", { desc = "Focus vertical buffer list" })
  vim.keymap.set("n", "<Tab>", "<cmd>SidebarNext<CR>", { desc = "Next buffer in sidebar" })
  vim.keymap.set("n", "<S-Tab>", "<cmd>SidebarPrev<CR>", { desc = "Prev buffer in sidebar" })
end
```

### サイドバーフォーカス時のキー操作

`:SidebarFocus` でサイドバーにフォーカスしている間は、以下のキーで操作できます。

| キー | 動作 |
| :--- | :--- |
| `j` / `↓` | 選択カーソルを下へ移動 |
| `k` / `↑` | 選択カーソルを上へ移動 |
| `J` | 選択中の項目を1つ下へ並べ替え（タブは `:tabmove +1`） |
| `K` | 選択中の項目を1つ上へ並べ替え（タブは `:tabmove -1`） |
| `Enter` | 選択中のタブ / バッファへ切替＋Neovim へフォーカス戻し |
| `d` / `x` | 選択中のタブ / バッファを閉じる |
| `Esc` / `q` | Neovim へフォーカス戻し |

---

## 設定ファイル

`$XDG_CONFIG_HOME/nvim_vblist_client/config.toml`（未設定時は `~/.config/nvim_vblist_client/config.toml`）に TOML 形式で設定を記述できます。ファイルが存在しない場合は以下のデフォルト値が使用されます。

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
# "nvim"（デフォルト: Neovim カラースキームへ自動追従）または "config"（手動固定）
source = "nvim"

# 以下は必要なキーだけ指定して上書き可能（"#RRGGBB" または透過背景用の "reset"）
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
# glyph のみ・color のみの部分上書きや、color = "reset"（行の文字色に追従）も可能
# 優先順位: filename > ext > filetype > 組み込みデフォルト > default
# [icons.ext.h]
# glyph = ""
# color = "#cba6f7"
#
# [icons.ext.cpp]
# color = "#89b4fa"
#
# [icons.filename."Makefile"]
# color = "#fab387"
#
# [icons.filetype.python]
# color = "#a6e3a1"
#
# [icons.default]
# glyph = ""
# color = "reset"
```

---

## ロードマップ

- [x] **Phase 1**: `nvim --embed` 起動、`ext_linegrid` 描画、キーボード転送、リサイズ・安全な終了処理
- [x] **Phase 2**: `bridge.lua` 自動注入、Tabpage 単位の垂直バッファリスト表示、TOML 設定読み込み
- [x] **Phase 3**: マウス操作・境界リサイズ・D&D 並べ替え、`:Sidebar*` コマンド＆キーボード操作、`:tabmove` 同期
- [x] **Phase 4**: LSP 診断カウント表示、非同期 Git ステータス、Nerd Font アイコン、重複ファイル名の親ディレクトリ補完
