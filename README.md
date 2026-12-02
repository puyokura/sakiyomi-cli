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
sakiyomi doctor
sakiyomi auth import-token --token "$TOKEN"
sakiyomi events list --table
sakiyomi events show 90241
```

`doctor` は接続・認証・公開設定を自己診断する。`auth import-token` は `GET /me` で検証してから状態ファイルへ保存する。

## コマンド

```sh
# 読み取り
sakiyomi events list
sakiyomi events show <id>
sakiyomi events history <id> --period 1w
sakiyomi positions list --tab active
sakiyomi positions stats
sakiyomi ledger list --currency coin
sakiyomi ledger stats
sakiyomi missions list
sakiyomi notices list
sakiyomi rankings list --period weekly
sakiyomi users show <user> --period 1w
sakiyomi users positions <user> --tab open
sakiyomi blocks list
sakiyomi events live

# コインが動く操作（いずれも --dry-run と --yes に対応）
sakiyomi buy --event <id> --option <id> --stake <n>
sakiyomi sell <position_id>
sakiyomi positions claim <position_id>
sakiyomi claim <mission_id>
sakiyomi transfer --to <user> --amount <n> --message <text>
sakiyomi invite-claim <code>
sakiyomi gift-exchange --batch <id> --items <json>

# コインを増やす
sakiyomi bonus status
sakiyomi wave play
sakiyomi btc1m status
sakiyomi btc1m bet --dir up --stake 10
sakiyomi btc1m lookup <request_id>
sakiyomi btc1m claim <round_id>

# 予約
sakiyomi schedule add --at 2026-12-01T12:00+09:00 --event <id> --option <id> --stake <n>
sakiyomi schedule list
sakiyomi schedule run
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

`buy` も `btc1m bet` も `--stake` はコインで、ポイントではない。`buy` の範囲は 10〜100,000 で、`btc1m` はサーバーが返す `min_stake` / `max_stake` を送信前に検査する。

`--period` は `1d` / `1w` / `1m` のような窓を取る `events history` と `users show` 向けで、それ以外の値は全期間を返す。`positions` と `users positions` の `--tab` は別物で、`positions` は `active` / `result`、`users positions` は `open` / `result` を取る。
`positions stats` と `ledger stats` は、一覧が返す範囲を合計する。サーバーは 100 件を上限にし、ページ送りのパラメータを無視するため、通算ではなく `counted` と `oldest` が示す窓の集計になる。

## 設定・認証

| 項目 | Windows | Linux / macOS |
| --- | --- | --- |
| 設定 | `%APPDATA%\sakiyomi\config.toml` | `~/.config/sakiyomi/config.toml` |
| 状態 | 同ディレクトリの `session.json` | 同左 |
| 予約 | 同ディレクトリの `schedule.json` | 同左 |

環境変数で上書きできる。フラグを渡した場合はそちらが優先される。

| 環境変数 | 対応フラグ | 用途 |
| --- | --- | --- |
| `SAKIYOMI_BASE` | `--base` | API のベース URL |
| `SAKIYOMI_TOKEN` | `--token` | セッションのトークン |
| `SAKIYOMI_CONFIG` | `--config` | 設定ファイルのパス |
| `SAKIYOMI_STATE` | `--state` | 状態ファイル（`session.json`）のパス |
| `SAKIYOMI_SCHEDULE` | `--schedule` | 予約ファイル（`schedule.json`）のパス |

解決の順は フラグ → 環境変数 → 設定ファイル → 既定値。どの値がどこから来たかは `doctor` が表示する。

ログインは `auth import-token` のみ。CLI 自身は OAuth を回さない。

```sh
sakiyomi auth import-token --token "$TOKEN"
sakiyomi auth status
sakiyomi auth logout
```

`--token` を都度渡せば状態ファイルを残さずに使える。

## MCP

```sh
sakiyomi mcp
```

stdio の JSON-RPC（`initialize` / `tools/list` / `tools/call`）で 29 個のツールを提供する。状態変更系は `confirm: true` が必須で、`dry_run: true` を付けると送信内容だけを返す。認証は CLI と同じ状態ファイルを共有する。
