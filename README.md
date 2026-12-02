# StatBar

Windows x64 向けの Rust 製パフォーマンス表示ツールです。FPS、GPU・CPU 使用率と温度、RAM 使用率、対応周辺機器のバッテリー残量を表示します。

## ビルドと起動

```powershell
cargo build --locked
cargo test --locked
cargo run --locked
```

通知領域の StatBar アイコンを右クリックすると、四隅の位置、タスクバー、FPS 計測、GPU、表示する周辺機器を切り替えられます。設定は `%LOCALAPPDATA%\StatBar\settings.json` に保存します。最初に起動したときは、旧 Rust 版 PerfRibbon の設定を引き継ぎます。

`cargo run -- --demo` ではリボンとタスクバーにサンプル値を表示します。`cargo run -- --probe` ではローカルのセンサー、機器、タスクバーの空き領域を確認できます。

## 配布

```powershell
.\package.ps1
```

Windows x64 用の `StatBar-<version>-windows-x64.exe` を `dist` に作成します。配布ファイルをそのまま起動できます。配布 EXE を `--licenses` 付きで実行すると、現在のフォルダーにライセンス通知の `StatBar-licenses.zip` を出力できます。

## リボンとタスクバーの表示

リボンとタスクバーでは項目名と数値の間に半角スペースを使い、バッテリー残量は機器のアイコンの右に表示します。リボンのパフォーマンス表示は次のようになります。

```text
■FPS 144 ■GPU 68%,62℃ ■CPU 24%,65℃ ■RAM 53%
```

どちらも数値欄に最低2桁分の幅を確保し、1桁と2桁の間で後続の項目が横に動かないようにしています。

- **Corner ribbon** の **Single line** をオンにすると、パフォーマンスの右にバッテリー残量を並べます。オフの場合は、残量を取得できた機器を2行目に表示します。
- **Taskbar** では **Performance** と **Battery** を個別にオンにできます。**Battery** だけを選ぶと、タスクバーの空き幅をバッテリー表示に使います。表示位置は、横向きのタスクバーの通知領域または時計の左側です。サブモニターには、Windows のタスクバー設定で「すべてのディスプレイにタスクバーを表示する」を有効にすると表示できます。背景は透明で、文字とアイコンの色は Windows のライト／ダーク設定に合わせます。バッテリーは空き幅に収まる機器まで表示します。

## 対応範囲

- FPS は StatBar が Windows の ETW を使って取得します。対象は最前面のアプリの DXGI（Direct3D 10～12）または Direct3D 9 の Present です。表示値はアプリがフレームを提示する頻度です。権限不足などで取得できない場合は、通知領域の **FPS capture** の下に理由が表示されます。
- NVIDIA は NVML、AMD は ADLX を使用します。CPU 温度は LibreHardwareMonitor が WMI に公開する対応センサーを読みます。取得できない場合は使用率のみ表示します。
- 周辺機器は Windows が残量を認識する Bluetooth 機器、標準 Battery Service を利用できる BLE 機器、対応コントローラー、標準 HID のバッテリー情報を提供する機器が対象です。対応する USB レシーバーや USB 直結機器にはメーカー固有の残量照会も行います。

### USB レシーバー・USB 直結の対応

周辺機器の残量取得と表示は StatBar.exe が行います。通知領域の **Peripheral batteries** で表示対象を選べます。開発環境では `cargo run --locked -- --probe` でも現在の取得結果を確認できます。

以下はバッテリー残量の照会に対応する機器です。機器ごとの実機確認は未実施です。

<table width="100%">
  <thead>
    <tr>
      <th scope="col" width="10%">メーカー</th>
      <th scope="col" width="10%">カテゴリ</th>
      <th scope="col" width="40%">対応機器</th>
      <th scope="col" width="40%">USB VID:PID（記載がある場合）</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td>8BitDo</td>
      <td>コントローラー</td>
      <td>Ultimate 2 / 3-mode / 2C / 2.4G / Ultimate Bluetooth、Pro 2 / 3、SN30 Pro、SF30 Pro</td>
      <td><code>2DC8:310B</code> / <code>2DC8:6012</code> / <code>2DC8:6013</code> ほか</td>
    </tr>
    <tr>
      <td>AJAZZ</td>
      <td>キーボード</td>
      <td>AK820 Max Plus</td>
      <td><code>1A2C:A036</code> / <code>1A2C:8FFF</code></td>
    </tr>
    <tr>
      <td>Alienware</td>
      <td>ヘッドセット</td>
      <td>AW920H</td>
      <td><code>413C:A515</code></td>
    </tr>
    <tr>
      <td>Arbiter Studio</td>
      <td>マウス</td>
      <td>Akitsu / Akitsu 3950 / Akitsu Medium</td>
      <td><code>373E:0009</code> / <code>373E:000A</code> / <code>373E:0038</code> / <code>373E:0039</code> / <code>373E:0066</code> / <code>373E:0067</code></td>
    </tr>
    <tr>
      <td rowspan="3">ASUS</td>
      <td>マウス</td>
      <td>ROG Chakram / Chakram X、Gladius II / III、Gladius III Aimpoint、Harpe Ace、Keris、Pugio II、Spatha X、Strix Carry / Impact II</td>
      <td><code>0B05:197F</code> / <code>0B05:1A72</code> ほか</td>
    </tr>
    <tr>
      <td>キーボード</td>
      <td>ROG Azoth シリーズ、Falchion、Strix Scope II 96 / 96 RX</td>
      <td><code>0B05:1A85</code> / <code>0B05:1A83</code> ほか</td>
    </tr>
    <tr>
      <td>ヘッドセット</td>
      <td>ROG Pelta / Delta II</td>
      <td><code>0B05:1B84</code> / <code>0B05:1AFA</code></td>
    </tr>
    <tr>
      <td>ATK / VXE</td>
      <td>マウス</td>
      <td>Dragonfly R1 系</td>
      <td><code>3554:F505</code> / <code>3554:F506</code> / <code>3554:F58A</code> / <code>3554:F58C</code> / <code>3554:F58E</code> / <code>3554:F58F</code></td>
    </tr>
    <tr>
      <td>Attack Shark</td>
      <td>キーボード</td>
      <td>X98</td>
      <td><code>1A2C:A034</code> / <code>1A2C:8FFF</code></td>
    </tr>
    <tr>
      <td>Audeze</td>
      <td>ヘッドセット</td>
      <td>Maxwell</td>
      <td><code>3329:4B18</code> / <code>3329:4B19</code> / <code>3329:4B1A</code> / <code>3329:4B1E</code> / <code>3329:4B28</code> / <code>3329:4B29</code></td>
    </tr>
    <tr>
      <td>BEITONG</td>
      <td>コントローラー</td>
      <td>KP20</td>
      <td><code>20BC:5128</code></td>
    </tr>
    <tr>
      <td>CHERRY</td>
      <td>キーボード</td>
      <td>MX 3.0S Wireless</td>
      <td><code>046A:00E3</code> / <code>046A:00EA</code></td>
    </tr>
    <tr>
      <td>Cooler Master</td>
      <td>マウス</td>
      <td>MM712 / MM731</td>
      <td><code>2516:0169</code> / <code>2516:0167</code> / <code>2516:01B7</code></td>
    </tr>
    <tr>
      <td rowspan="2">Corsair</td>
      <td>マウス</td>
      <td>Dark Core RGB Pro SE / Scimitar Elite SE Wireless / Sabre V2 Pro Ultralight Wireless</td>
      <td><code>1B1C:1BDC</code> / <code>1B1C:2B00</code> / <code>1B1C:2B2A</code></td>
    </tr>
    <tr>
      <td>ヘッドセット</td>
      <td>Void / Void Pro / Void Elite / HS70 / HS80 の一部、HS80 MAX Wireless</td>
      <td><code>1B1C:1B1C</code> / <code>1B1C:0A14</code> / <code>1B1C:0A56</code>、<code>1B1C:0A97</code> ほか</td>
    </tr>
    <tr>
      <td>Darmoshark</td>
      <td>マウス</td>
      <td>M3</td>
      <td><code>248A:FF30</code></td>
    </tr>
    <tr>
      <td>Endgame Gear</td>
      <td>マウス</td>
      <td>OP1w 4K / XM2w 4K（v1 / v2）</td>
      <td><code>3367:1970</code></td>
    </tr>
    <tr>
      <td>Finalmouse</td>
      <td>マウス</td>
      <td>UltralightX / Starlight X</td>
      <td><code>361D:0100</code> / <code>361D:0300</code> / <code>361D:0301</code></td>
    </tr>
    <tr>
      <td>Flydigi</td>
      <td>コントローラー</td>
      <td>Vader 5 Pro</td>
      <td><code>37D7:2401</code></td>
    </tr>
    <tr>
      <td>Fractal Design</td>
      <td>ヘッドセット</td>
      <td>Scape</td>
      <td><code>36BC:2001</code> / <code>36BC:0001</code></td>
    </tr>
    <tr>
      <td>GameSir</td>
      <td>コントローラー</td>
      <td>Nova 系 / Cyclone 2</td>
      <td><code>3537:100F</code> / <code>3537:1098</code> / <code>3537:1040</code> / <code>3537:100B</code></td>
    </tr>
    <tr>
      <td>Glorious</td>
      <td>マウス</td>
      <td>Model O / D / O- / D- Wireless、Model O 2 Wireless、Model D 2 PRO</td>
      <td><code>258A:2011</code> / <code>258A:2022</code> / <code>258A:2033</code> ほか</td>
    </tr>
    <tr>
      <td>G-Wolves</td>
      <td>マウス</td>
      <td>Fenrir、HTX、HTS、HSK、HTR、HT-S2、Lycan、WARG、VUK 系</td>
      <td><code>33E4:3854</code> ほか</td>
    </tr>
    <tr>
      <td>HECATE</td>
      <td>マウス</td>
      <td>G5M PRO など同方式のマウス</td>
      <td><code>35BB:D3FA</code> / <code>35BB:D3FB</code> / <code>35BB:D3FC</code> / <code>35BB:D3FD</code></td>
    </tr>
    <tr>
      <td>Hitscan</td>
      <td>マウス</td>
      <td>Hyperlight / Hyperlight X / Hyperlight N</td>
      <td><code>3770:0200</code> / <code>3770:0136</code> / <code>3770:0194</code></td>
    </tr>
    <tr>
      <td rowspan="2">HyperX</td>
      <td>マウス</td>
      <td>Pulsefire Haste 2 / Haste 2 Core Wireless</td>
      <td><code>03F0:0AB5</code> / <code>03F0:0D97</code> / <code>03F0:0F98</code></td>
    </tr>
    <tr>
      <td>ヘッドセット</td>
      <td>Cloud II / II Core / III / III S Wireless、Cloud Alpha / Alpha 2 Wireless、Cloud Stinger Core Wireless / Cloud Core Wireless DTS</td>
      <td><code>0951:1718</code> / <code>03F0:0C9D</code> / <code>03F0:098D</code>、<code>03F0:0A93</code> / <code>0951:170B</code> / <code>0951:1713</code> / <code>0951:173F</code> ほか</td>
    </tr>
    <tr>
      <td>Jabra</td>
      <td>ヘッドセット</td>
      <td>Evolve3 75 ほか</td>
      <td><code>0B0E:24C7</code> / <code>0B0E:2E51</code> ほか</td>
    </tr>
    <tr>
      <td>JBL</td>
      <td>ヘッドセット</td>
      <td>Quantum 350 Wireless、Quantum 520 / 520X / 650 / 650X / 850 / 950 / 950X Wireless</td>
      <td><code>0ECB:206B</code></td>
    </tr>
    <tr>
      <td>Keychron</td>
      <td>マウス</td>
      <td>M1、M2、M2 mini、M3、M3 mini、M6、M7</td>
      <td><code>3434:D030</code> / <code>3434:D031</code></td>
    </tr>
    <tr>
      <td>LAMZU</td>
      <td>マウス</td>
      <td>Maya、Maya X、Maya X V2、Tachi、Tachi Lite、Inca、Paro、Thorn、Thorn V2、Atlantis OG Champion、Atlantis Mini</td>
      <td>—</td>
    </tr>
    <tr>
      <td rowspan="2">Logitech</td>
      <td>マウス・キーボードなど</td>
      <td>HID++ 2.0 対応機器</td>
      <td>—</td>
    </tr>
    <tr>
      <td>ヘッドセット</td>
      <td>G435 LIGHTSPEED、G533 / G535、G735 LIGHTSPEED</td>
      <td><code>046D:0ADF</code>、<code>046D:0A66</code> / <code>046D:0AC4</code>、<code>046D:0AD8</code></td>
    </tr>
    <tr>
      <td>Machenike</td>
      <td>マウス</td>
      <td>L7 Arctic / L7 Mix</td>
      <td><code>248A:FF4E</code> / <code>248A:FF4C</code></td>
    </tr>
    <tr>
      <td>MCHOSE</td>
      <td>ヘッドセット</td>
      <td>V9 Pro 2</td>
      <td><code>3837:6011</code></td>
    </tr>
    <tr>
      <td>MOONDROP</td>
      <td>ヘッドセット</td>
      <td>GM01 Pro</td>
      <td><code>35D8:0133</code></td>
    </tr>
    <tr>
      <td>MSI</td>
      <td>マウス</td>
      <td>VERSA 300 ELITE WIRELESS、Clutch GM31 Lightweight Wireless</td>
      <td><code>0DB0:9E22</code> / <code>0DB0:0D3C</code> / <code>0DB0:0D3B</code></td>
    </tr>
    <tr>
      <td>Niceboy</td>
      <td>マウス</td>
      <td>MW400</td>
      <td><code>248A:FA02</code></td>
    </tr>
    <tr>
      <td>Ninjutso</td>
      <td>マウス</td>
      <td>Sora V2</td>
      <td>—</td>
    </tr>
    <tr>
      <td>NZXT</td>
      <td>マウス</td>
      <td>Lift Elite Wireless</td>
      <td><code>1E71:2129</code> / <code>1E71:2101</code></td>
    </tr>
    <tr>
      <td>Poly / Plantronics</td>
      <td>ヘッドセット</td>
      <td>Voyager 8200 UC など</td>
      <td><code>047F:02EE</code> / <code>047F:02F7</code></td>
    </tr>
    <tr>
      <td>Pulsar</td>
      <td>マウス</td>
      <td>X2 V3、X2 V3 eS</td>
      <td><code>3710:5402</code> / <code>3710:5403</code></td>
    </tr>
    <tr>
      <td rowspan="2">Razer</td>
      <td>マウス</td>
      <td>Mamba Wireless、Viper Ultimate、DeathAdder V2 Pro、Basilisk X HyperSpeed、Basilisk Ultimate、Orochi V2、Viper V2 Pro、Basilisk V3 Pro、DeathAdder V3 Pro、Viper V3 Pro、Atheris、Lancehead Wireless、Pro Click、Naga Pro、Naga V2 Pro、Naga V2 HyperSpeed、Pro Click Mini、DeathAdder V2 X HyperSpeed、Viper Mini Signature Edition、Cobra Pro、Viper V3 HyperSpeed、Basilisk V3 X HyperSpeed、DeathAdder V4 Pro、DeathAdder V3 HyperSpeed、Basilisk V3 Pro 35K、Viper V4 Pro</td>
      <td><code>1532:0072</code>、<code>1532:007B</code>、<code>1532:007D</code>、<code>1532:0083</code>、<code>1532:0088</code>、<code>1532:0094</code>、<code>1532:00A6</code>、<code>1532:00AB</code>、<code>1532:00B7</code> / <code>1532:00C3</code>、<code>1532:00C1</code>、<code>1532:0062</code>、<code>1532:006F</code>、<code>1532:0077</code>、<code>1532:0090</code>、<code>1532:00A8</code>、<code>1532:00B4</code>、<code>1532:009A</code>、<code>1532:009C</code>、<code>1532:009F</code>、<code>1532:00B0</code>、<code>1532:00B8</code>、<code>1532:00B9</code>、<code>1532:00BF</code>、<code>1532:00C5</code>、<code>1532:00CD</code>、<code>1532:00E6</code></td>
    </tr>
    <tr>
      <td>ヘッドセット</td>
      <td>Barracuda X (2022)、BlackShark V2 HyperSpeed / V2 Pro (2023)、BlackShark V2 Pro (2020)、BlackShark V3 / V3 Pro / V3 X</td>
      <td><code>1532:0550</code>、<code>1532:0565</code> / <code>1532:0555</code>、<code>1532:0528</code>、<code>1532:0576</code> / <code>1532:0577</code> / <code>1532:0579</code> / <code>1532:057A</code> / <code>1532:057C</code> / <code>1532:057D</code></td>
    </tr>
    <tr>
      <td>Redragon</td>
      <td>マウス</td>
      <td>M916 Pro 1K など同方式のマウス</td>
      <td><code>3554:F55E</code> / <code>3554:F55D</code></td>
    </tr>
    <tr>
      <td>Royal Kludge</td>
      <td>マウス</td>
      <td>MG6 Pro</td>
      <td><code>2E3C:00A5</code> / <code>2E3C:00A6</code> / <code>2E3C:00E5</code> / <code>2E3C:00E6</code></td>
    </tr>
    <tr>
      <td rowspan="2">Sony</td>
      <td>ヘッドセット</td>
      <td>INZONE Buds、INZONE H5 / H9 II</td>
      <td><code>054C:0EC2</code>、<code>054C:0EBF</code> / <code>054C:0FA8</code></td>
    </tr>
    <tr>
      <td>コントローラー</td>
      <td>DualShock 4、DualSense、DualSense Edge</td>
      <td>—</td>
    </tr>
    <tr>
      <td>Sprime</td>
      <td>マウス</td>
      <td>PM1</td>
      <td>—</td>
    </tr>
    <tr>
      <td rowspan="2">SteelSeries</td>
      <td>マウス</td>
      <td>Aerox 3 / 5 / 9 Wireless、Prime Wireless</td>
      <td>—</td>
    </tr>
    <tr>
      <td>ヘッドセット</td>
      <td>Arctis 1 / 7X Wireless、Arctis 7 / 7+、Arctis Pro、Nova 3P Wireless、Nova 5、Arctis 9 / Pro Wireless、Arctis Nova 7 / 7X / 7P、Arctis Nova Pro Wireless、Arctis Nova Elite、Arctis GameBuds</td>
      <td><code>1038:12C2</code> / <code>1038:1290</code> / <code>1038:2202</code> / <code>1038:12E0</code> / <code>1038:225D</code>、<code>1038:2244</code>、<code>1038:230A</code> ほか</td>
    </tr>
    <tr>
      <td>VAXEE / ZYGEN</td>
      <td>マウス</td>
      <td>NP-01S V2 ほか</td>
      <td><code>3057:1002</code> / <code>3057:2002</code> / <code>3057:1011</code></td>
    </tr>
    <tr>
      <td>WLMouse</td>
      <td>マウス</td>
      <td>Beast X V2、Beast X Mini Pro、Beast X Pro、Beast MAX、Beast X Mini、Sword X 8K、Beast X 8K</td>
      <td>—</td>
    </tr>
    <tr>
      <td>ZOWIE</td>
      <td>マウス</td>
      <td>EC-CW シリーズ</td>
      <td><code>04A5:8005</code> / <code>04A5:8006</code></td>
    </tr>
  </tbody>
</table>

機種固有の取得方法は Wireless Device Battery Monitor の機器情報や公開プロトコル資料を参考にしています。 [Logitech HID++ 2.0](https://github.com/Logitech/cpg-docs/tree/master/hidpp20) · [PulsarBattery](https://github.com/darthsoup/PulsarBattery) · [OpenRazer の機種表](https://github.com/openrazer/openrazer#mice) · [Wireless Device Battery Monitor](https://git.krisgfx.com/krisgfx/Wireless-Device-Battery-Monitor#supported-devices)

