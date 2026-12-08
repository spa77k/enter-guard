# EnterGuard

![EnterGuard icon](assets/EnterGuard.png)

Discordのデスクトップアプリで、Enterを改行に、ショートカットを送信に変えるキー変換ツールです。Discord非公式です。WindowsとMacで使えます。

## 何をするか

実行ファイル名が「Discord」で始まるアプリ（通常版・PTB・Canary）が最前面のときだけ働きます。ブラウザー版Discordとスマートフォンは対象外です。

| 押すキー | 変換後 |
|---|---|
| Enter | Shift+Enter（改行） |
| Ctrl+Enter（Windows）／⌘Enter（Mac） | Enter（送信） |
| Shift・Alt・Windowsキー付きEnter（Windows）／Shift・Control・Option付きEnter（Mac） | そのまま |

長押ししても、1回の押下につき1回だけ変換します。

## 入れ方

### Windows

[EnterGuard-win-x64.exe](https://github.com/spa77k/enter-guard/releases/latest/download/EnterGuard-win-x64.exe)をダウンロードし、好きな場所に置いてダブルクリックします。インストーラー・管理者権限・.NETは不要です。対象はWindows 11 x64です。

コード署名がないため、SmartScreenの警告が出ることがあります。配布元を確認したうえで、「詳細情報」→「実行」で起動できます。

### Mac

ターミナルで次の1行を実行します。対象はmacOS 13以降です。

```sh
curl -fsSL https://raw.githubusercontent.com/spa77k/enter-guard/main/scripts/install-mac.sh | sh
```

最新リリースの`EnterGuard-mac.zip`（Apple Silicon・Intel両対応）を取得し、`/Applications`（書き込めなければ`~/Applications`）に`EnterGuard.app`を入れて起動します。同じコマンドで更新もできます。

手動で入れるなら、[リリースページ](https://github.com/spa77k/enter-guard/releases/latest)から`EnterGuard-mac.zip`を落として展開し、アプリケーションフォルダーへ移します。初回にmacOSが起動を止めたときは、[Appleの手順](https://support.apple.com/ja-jp/102445)で開きます。

## 消し方

### Windows

PowerShellで次の1行を実行すると、起動中のEnterGuardを終了して、そのexeを削除します。

```powershell
Get-Process EnterGuard* -ErrorAction SilentlyContinue | ForEach-Object { $p = $_.Path; $_.Kill(); $_.WaitForExit(); Remove-Item -LiteralPath $p }
```

起動していないときは、置いたexeを削除するだけです。設定ファイルやレジストリは使わないため、ほかに消す物はありません。

### Mac

ターミナルで次の1行を実行すると、起動中なら終了し、アクセシビリティの許可を取り消して、`EnterGuard.app`を削除します。

```sh
pkill -x enter-guard; tccutil reset Accessibility works.spa77.enterguard; rm -rf /Applications/EnterGuard.app ~/Applications/EnterGuard.app
```

## 使い方

- **有効にする：** 起動直後は必ず停止中です。画面の「有効にする」を押すと変換が始まります。
- **一時停止：** Windowsは Ctrl+Alt+F10 か、画面・通知領域の「一時停止する」。Macは ⌘⌥F10（環境によってはfnも）か、画面・メニューの「一時停止する」。停止キーでは再開しません。再開は画面から行います。
- **画面を隠す：** Windowsは「通知領域にしまう」（変換状態は変わりません）。通知領域アイコンのダブルクリックで画面、右クリックで「画面を開く／有効・一時停止／終了」を選べます。Macは赤い閉じるボタンで隠れ、メニューの「画面を開く」で戻ります。
- **終了：** Windowsは「終了する」。二重起動はしません。Macは ⌘Q か「終了する」。

Macの初回は、「有効にする」を押すとアクセシビリティの許可を求める画面が出ます。システム設定でEnterGuardを許可してから、もう一度「有効にする」を押してください。更新後に有効にならないときは、「プライバシーとセキュリティ」→「アクセシビリティ」でEnterGuardを一覧から削除（−）し、「有効にする」から許可し直します。Apple Developer ID署名のないアドホック署名のため、更新ごとに別のアプリ扱いになることがあります。

## 注意

入力欄の種類（チャット欄・検索欄など）や、日本語IMEの変換中かどうかは判定しません。変換確定・検索・ログインなどで困るときは、一時停止してください。

## プライバシー

入力本文の取得、キー履歴の記録、外部通信はしません。Discordのファイル変更、DLL注入、API操作、トークン取得もしません。設定ファイルやレジストリへの書き込みもしません。

仕組みは、Windowsが低レベルキーボードフックで本人が押したEnterを置き換え（SendInput）、Macがイベントタップで本人が押したEnterの修飾キーを書き換えるものです。

## ソースからビルド

Rust製で、ソースは`rust/`にあります。Rustのバージョンは`rust/rust-toolchain.toml`で固定しています。

Windows（Visual Studio Build ToolsのC++が必要）：

```sh
cd rust
cargo test
cargo build --release
```

`rust/target/release/enter-guard.exe`ができます。

Mac：`./scripts/package_macos.sh`を実行すると、`artifacts/EnterGuard.app`と`artifacts/EnterGuard-mac.zip`ができます。

GitHub ActionsがpushごとにWindows・Macでテストとビルドを行い、`v*`タグをpushするとリリース（`EnterGuard-win-x64.exe`、`EnterGuard-mac.zip`、`SHA256SUMS.txt`）を作ります。

## ライセンス・Discordとの関係

MITライセンスです。Discordの商標はその権利者に帰属します。アプリアイコンは独自に作ったもので、Discordのロゴではありません。

Discordの公式・提携ではありません。クライアントの改変やアカウントの自動操作はせず、本人が押したキーだけを変換しますが、規約上の許可やアカウントへの影響を保証するものではありません。参考：[Discord利用規約](https://discord.com/terms)
