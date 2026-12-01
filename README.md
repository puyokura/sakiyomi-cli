# sakiyomi-cli

サキヨミ（`sakiyomi.app`）の予想イベントをターミナルから読む・買う・売るための非公式クライアント。単一バイナリで、CLI と MCP サーバーの両方になる。

## インストール

Releases から対象 OS のバイナリを取得するか、ソースからビルドする。

```sh
cargo build --release
# 生成物: target/release/sakiyomi
```

## クイックスタート

```sh
sakiyomi doctor                          # 接続・認証・公開設定を自己診断
sakiyomi auth import-token --token "$TOKEN"   # アプリで確立したトークンを取り込む
sakiyomi events list --table             # 予想イベントの一覧
sakiyomi buy --event 90241 --option 110224 --stake 100 --dry-run
```

`buy` は実際にポイントを動かす。まず `--dry-run` で送信内容を確認し、実行時は確認プロンプトか `--yes` を付ける。

## コマンド

```sh
# 読み取り
sakiyomi events list [--table]           # 一覧（既定 JSON）
sakiyomi events show <id>                # 板（mode の選択肢と prob）
sakiyomi events history <id> [--period]  # 価格・確率の履歴
sakiyomi positions list [--tab result]   # 自分のポジション
sakiyomi ledger [--currency coin]        # ポイント・コインの台帳
sakiyomi missions / notices / rankings / users / blocks

# 金銭が動く操作（いずれも --dry-run と --yes に対応）
sakiyomi buy    --event <id> --option <id> --stake <n>
sakiyomi sell   --position <id>
sakiyomi claim  --position <id>              # 的中分の払い戻し（all も可）
sakiyomi transfer --to <user> --amount <n> --message <text>
sakiyomi invite-claim --code <code>
sakiyomi gift-exchange --batch <id> --items <json>

# コインを増やす
sakiyomi bonus status                    # ログインボーナス・ミニゲームの残り
sakiyomi wave play                       # ミニゲームを画面なしで遊ぶ
sakiyomi btc1m status                    # 1 分 BTC のラウンドと残高
sakiyomi btc1m bet --dir up --stake 10   # 次のラウンドに賭ける
sakiyomi btc1m claim <round_id>          # 的中分を受け取る

# 予約
sakiyomi schedule add --at 2026-12-01T12:00+09:00 --event <id> --option <id> --stake <n>
sakiyomi schedule list
sakiyomi schedule run                    # 常駐して待つ（--once で 1 回だけ）
```

| 終了コード | 意味 |
| --- | --- |
| 0 | 成功 |
| 1 | 実行失敗・サーバー拒否 |
| 2 | 引数不正 |
| 3 | 確認プロンプトで拒否 |
| 4 | 送信されなかった（通信断を送信前に検出） |
| 5 | 結果不明（送信後に切断。再実行しないこと） |
| 6 | 未認証・認証切れ |

`--stake` はコイン、`buy` の `--stake` もコインで、ポイントではない。範囲は 10〜100,000。

## 設定・認証

| 項目 | Windows | Linux / macOS |
| --- | --- | --- |
| 設定 | `%APPDATA%\sakiyomi\config.toml` | `~/.config/sakiyomi/config.toml` |
| 状態 | 同ディレクトリの `session.json` | 同左 |
| 予約 | 同ディレクトリの `schedule.json` | 同左 |

環境変数 `SAKIYOMI_BASE` / `SAKIYOMI_TOKEN` / `SAKIYOMI_CONFIG` / `SAKIYOMI_STATE` / `SAKIYOMI_SCHEDULE`、または `--base` / `--token` / `--config` / `--state` / `--schedule` で上書きする。

ログインは `auth import-token` のみ。CLI 自身は OAuth を回さない。

```sh
sakiyomi auth import-token --token "$TOKEN"   # GET /me で検証してから保存
sakiyomi auth status                          # 保存済みかどうか
sakiyomi auth logout
```

`--token` を都度渡せば状態ファイルを残さずに使える。

## MCP

```sh
sakiyomi mcp
```

stdio の JSON-RPC（`initialize` / `tools/list` / `tools/call`）で 27 個のツールを提供する。状態変更系は `confirm: true` が必須で、`dry_run: true` を付けると送信内容だけを返す。認証は CLI と同じ状態ファイルを共有する。
