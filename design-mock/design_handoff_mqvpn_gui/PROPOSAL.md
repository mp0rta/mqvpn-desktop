# mqvpn GUI — Tauri 実装提案（提案材料）

対象: https://github.com/mp0rta/mqvpn のクロスプラットフォームGUIクライアント
モック: `mqvpn GUI.dc.html`（本フォルダ同梱、実装の見た目・挙動の基準）

## 1. 技術スタック（推奨）

- **Tauri v2** + **React + TypeScript + Vite**（フロント）/ **Rust**(バックエンド)
- 理由: モックはReactベースの状態機械で書かれており、そのまま移植しやすい。Tauriはバイナリが軽く、Linux/Windows両対応（mqvpnクライアントの対応OSと一致）。
- スタイリングは design tokens を CSS変数で移植（README参照）。UIライブラリは不要（コンポーネントが少なく自前実装が最速）。

## 2. mqvpn本体との統合 — 3案

| 案 | 内容 | 難易度 | 備考 |
|---|---|---|---|
| **A. サイドカー（推奨・第1段階）** | mqvpn CLIバイナリを同梱し、`tauri-plugin-shell`で `mqvpn --mode client ...` を起動。GUIは設定ファイル生成とプロセス管理・ログ解析を担当 | 低 | TUN作成に管理者権限が必要（下記3） |
| B. 常駐デーモン + GUI | 特権デーモン(systemdサービス/Windowsサービス)がトンネルを管理、GUIはIPC(unix socket/名前付きパイプ)で接続 | 中 | 起動毎の権限昇格が不要。Speedify型。第2段階として推奨 |
| C. libmqvpn FFI | sans-I/Oの `libmqvpn` をRustから直接バインド | 高 | 最も密結合だが工数大。将来課題 |

## 3. 権限昇格（TUNデバイス作成に必要）

- Linux: `pkexec`(polkit) でサイドカーのみ昇格、または案Bのsystemdサービス
- Windows: UACマニフェストで昇格、またはWindowsサービス化
- GUI自体は非特権のまま。**デーモン死活監視を必ず入れる**（Speedifyの「UIが真っ白」問題の回避。接続不能時は明示エラー表示）

## 4. 統計・状態の取得（要注意）

- mqvpnの Control API (JSON over TCP) は**サーバー側のみ**。クライアント側のスループット/経路状態APIは現状ない
- 第1段階: CLIのログ出力パース + OS側の統計（`/proc/net/dev`, Windows `GetIfEntry2`）で経路別レートを算出
- 恒久策: クライアント側 control API を上流(mqvpn)に提案・コントリビュートするのが理想

## 5. マイルストーン案

1. **M1**: UI移植（モック同等・ダミーデータ、全画面+ライト/ダーク）
2. **M2**: サイドカー統合（接続/切断、設定ファイル生成、権限昇格、ログからの状態反映）
3. **M3**: 経路別統計・ライブグラフ（OS統計ベース）、トレイ常駐、自動再接続表示
4. **M4**: デーモン化(案B)、パッケージング(deb / msi / dmg)

## 6. モックからの変更点（実装時）

- macOS風トラフィックライトとデスクトップ背景はモック演出 → **OSネイティブのウィンドウ枠**を使用（固定サイズ 384×700、リサイズ不可、システムトレイ常駐）
- 「Demo: simulate a Wi-Fi drop」ボタンは開発ビルドのみ
- テーマはOS設定に追従（`prefers-color-scheme`）+ 手動切替

## 7. 指示資料の使い方

Claude Code には `PROMPT.md` の文面を渡し、`README.md`（詳細仕様）と `mqvpn GUI.dc.html`（見た目の基準）を参照させてください。
