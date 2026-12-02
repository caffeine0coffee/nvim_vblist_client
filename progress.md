# Progress: `nvim_vblist_client`

開発の進捗状況と対応履歴を記録するファイル。

---

## 現在のフェーズ

- **Phase 0: 設計・ドキュメント整備** — 完了
- **Phase 1: 最小動作プロトタイプ** — 未着手
- **Phase 2: 垂直タブバー基盤** — 未着手
- **Phase 3: インタラクション** — 未着手
- **Phase 4: リッチ表示・仕上げ** — 未着手

---

## タスクチェックリスト

### Phase 0: 設計・ドキュメント整備
- [x] 要件ヒアリング・アーキテクチャ決定
- [x] `blueprint.md` 作成
- [x] `progress.md` 作成
- [x] `GEMINI.md` 作成

### Phase 1: 最小動作プロトタイプ
- [ ] Cargo プロジェクト初期化・依存クレート設定（`crossterm`, `ratatui`, `tokio`, `rmpv`, `serde`, `toml` 等）
- [ ] `nvim --embed` 子プロセス起動と msgpack-rpc 通信基盤（stdio）実装
- [ ] `ext_linegrid` + `ext_tabline` UI アタッチとグリッド描画（CJK全角文字・カーソル形状同期含む）
- [ ] キーボード入力の `nvim_input` 転送
- [ ] 端末リサイズ対応・パニック/終了時の端末状態復元

### Phase 2: 垂直タブバー基盤
- [ ] `config.rs` 実装（TOML設定ファイル読み込み・デフォルト値）
- [ ] `bridge.lua` 実装および起動時注入（状態スナップショット通知・デバウンス）
- [ ] `sidebar/model.rs` 実装（Tabpage→Window ツリー＋Hidden Buffers 抽出・カスタム順序管理）
- [ ] 左サイドバー＋境界線＋右Neovimグリッドのレイアウト描画

### Phase 3: インタラクション
- [ ] マウスイベント処理（クリック切替、中クリック/×で閉じる、ホイールスクロール）
- [ ] 境界ドラッグによるサイドバー幅リサイズ（`nvim_ui_try_resize` デバウンス付き）
- [ ] マウス座標変換による Neovim 側 `nvim_input_mouse` 転送
- [ ] ドラッグ＆ドロップによる順序変更（Tabpage は `:tabmove` 同期、Window/Hidden Buffers はクライアント側順序管理）
- [ ] Neovim 側 `:Sidebar*` コマンド連携とサイドバーフォーカス時のキーボード操作（`j/k/J/K/Enter/d/Esc`）

### Phase 4: リッチ表示・仕上げ
- [ ] LSP 診断カウント（Error / Warn）の表示
- [ ] Rust 非同期 Git ワーカー実装（`git status --porcelain` デバウンス・キャッシュ・状態表示）
- [ ] Nerd Font アイコン対応
- [ ] 重複ファイル名の親ディレクトリパス補完表示

---

## 対応履歴（Changelog）

### 2026-12-01
- **設計完了**: 要件定義およびアプリケーション構成（Rust + `ratatui` + `crossterm` + `tokio` + `nvim --embed` UI プロトコル）を確定。
- **ドキュメント作成**: `blueprint.md`、`progress.md`、`GEMINI.md` を作成。
