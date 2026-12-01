# StatBar

Windows x64 向けの Rust 製パフォーマンス表示ツールです。FPS、GPU・CPU 使用率と温度、RAM 使用率、対応周辺機器のバッテリー残量を表示します。

## ビルドと起動

```powershell
cargo build --locked
cargo test --locked
cargo run --locked
```

通知領域の StatBar アイコンを右クリックすると、四隅の位置、タスクバー、FPS 計測、GPU、表示する周辺機器を切り替えられます。設定は `%LOCALAPPDATA%\StatBar\settings.json` に保存します。最初に起動したときは、旧 Rust 版 PerfRibbon の設定を引き継ぎます。

`cargo run -- --demo` ではサンプル値を表示します。`cargo run -- --probe` ではローカルのセンサー、機器、タスクバーの空き領域を確認できます。

## 配布

```powershell
.\package.ps1
```

Windows x64 の ZIP を `dist` に作成します。PresentMon 2.6.0 は必要に応じて公式リリースからダウンロードし、ハッシュを検証します。既に入手済みの場合は `-PresentMonPath` で指定できます。配布 ZIP を展開して `StatBar.exe` を起動してください。

## 対応範囲

- FPS は PresentMon が取得できるゲームの Present 間隔を使用します。権限などで取得できない場合はトレイのメニューで状態を確認できます。開発時に FPS を試すには、検証済みの `PresentMon-2.6.0-x64.exe` を `tools` に置くか、実行ファイルと同じフォルダーに `PresentMon.exe` を置きます。
- NVIDIA は NVML、AMD は ADLX を使用します。CPU 温度は LibreHardwareMonitor が WMI に公開する対応センサーを読みます。取得できない場合は使用率のみ表示します。
- 周辺機器は Windows が残量を認識する Bluetooth 機器、標準 Battery Service を利用できる BLE 機器、対応コントローラー、標準 HID のバッテリー情報を提供する機器が対象です。USB レシーバーは機種・接続方式によって残量を取得できない場合があります。
- タスクバー表示をオンにすると、横向きのメインおよびサブモニターのタスクバーに表示します。表示位置は通知領域または時計の左側の空き部分です。サブモニターには、Windows のタスクバー設定で「すべてのディスプレイにタスクバーを表示する」を有効にすると表示できます。背景は透明で、文字とアイコンの色は Windows のライト／ダーク設定に合わせます。空き幅が狭まると、バッテリー表示は幅に収まる機器までになります。

