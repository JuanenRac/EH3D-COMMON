<!-- =============================================================================
EH3D-COMMON
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_BANNER.svg" alt="EH3D-COMMON banner" width="100%">
</p>

# 🧱 EH3D-COMMON

<p align="center"><a href="README.md">🇺🇸 English</a> | <a href="README_spa.md">🇪🇸 Español</a> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | 🇯🇵 <b>日本語</b> | <a href="README_por.md">🇵🇹 Português</a></p>

### EH3D Fabrication Suite の共通データモデル：プロジェクト コンテナ、メタデータ、整合性チェック、機械テレメトリ

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust-DEA584.svg" alt="Rust">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Version-0.5.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-functional-2EA043.svg" alt="Maturity">
</p>

---

**正直さの確認 - 今日実際に動くもの：** プロジェクト コンテナ（`.eh3dproj`）、プロジェクトのメタデータ、SHA-256 による整合性チェック、機械テレメトリの型、スイートの配色を備えた Rust ライブラリと、スイートの ESP32 ノードがすべてコピーして使うファームウェア基盤（95 ファイルと、コピーを同一に保つツール）。1620 件のテストがコンピューター上で動きます。穴あけ・ルーティングのプログラムとモダンなインターフェースは、共有クレートでファイルを読み込み作業を描画しますが、機械でも基板でも実行されたことはありません。

---

> **安全性とセキュリティの現状：** このライブラリは安全装置ではなく、これで機械を制御したことはありません。コンテナは、誤って壊れた、または変更されたパッケージを検出しますが、`.eh3dproj` パッケージは署名も暗号化もされていないため、誰がプロジェクトを書いたかは証明できません（`eh3d-project` の `.eh3d` プロジェクトは署名でき、ブランチは暗号化できます）。他人から受け取ったパッケージは信頼できない入力なので、エントリ名・サイズ・数に上限を設けています。

## 📋 ひと目で

| | |
|---|---|
| バージョン | `0.5.7` |
| 成熟度 | 機能する |
| テスト | 1620 |
| 技術スタック | Rust（ライブラリ クレート）と C++17（ファームウェア基盤） |
| 実機での動作 | 該当なし：データ ライブラリで、機械とは通信しません。ファームウェア基盤は基板で動いたことがありません |

**移動先：** [概要](#-概要) · [アーキテクチャ](#-アーキテクチャ) · [クイックスタート](#-クイックスタート) · [テスト](#-テスト) · [構成](#-リポジトリの構成) · [関連](#-関連プロジェクト)

## 🚦 プロジェクトの状況

各行はこのリポジトリの一部分で、信号は今日どこまで進んでいるかを示します。計画ではなく、リポジトリが示せるもの（テスト、ビルド、実行）に基づいて書かれています。

🟢 完了・検証済み · 🟡 動作する（既知の制限あり） · 🟠 一部のみ、または未検証 · 🔴 未実装または動作しない

| 領域 | 状態 | ここでの意味 |
|---|---|---|
| コンテナ | 🟡 | `.eh3dproj` は各エントリの SHA-256 記録を持つ標準の ZIP で、読み書きができ、壊れた・変更された・未記載・危険なエントリを拒否します。今のところ読み書きするのは自身のテストだけです。 |
| メタデータ | 🟡 | プロジェクトのメタデータ（単位、ゼロ点、レイヤー、工具、ツールパス、基準マーク）は検証され、セマンティックなフォーマット バージョンを持ちます。1.0.0 が最初のフォーマットなので、移行はまだありません。 |
| テレメトリとテーマ | 🟡 | 軸、スピンドル、機械の状態、重大度付きの GRBL アラーム コード、コントラスト チェック付きのスイートの配色。すべてテスト済みです。 |
| テスト | 🟡 | 1620 件のテストが通ります（`cargo test --workspace`）：メインクレートのモジュール内 26 件、コンテナ 35 件、三十一の共有クレートで 1559 件。 |
| セキュリティ | 🟡 | 危険な名前、大きすぎる／多すぎるエントリ、変更されたエントリは拒否されます。パッケージは署名も暗号化もされておらず、独立したレビューは受けていません。 |
| ファームウェア基盤 | 🟠 | `tools/sync_firmware_base.py` が同一に保つ 95 ファイル：ESP32 ノード EH3D-NODE-BUNGARD と EH3D-NODE-BUNGARD-AUX が共有する 50 ファイル（うち 48 は両方が使用し、33 は EH3D-NODE-PNP-HEAD と EH3D-NODE-PNP-FEEDER も使用。この 2 つのノードのホストテストでコンピューター上でのみテスト）と、2 つのタッチ画面 EH3D-NODE-BUNGARD-HMI と EH3D-NODE-HMI-GUI が共有する 45 ファイル。基板では動かしていません。 |
| 他のプログラムでの利用 | 🟡 | ワークスペースのクレートはスイートのプログラムが使っています（パスで参照するため、リポジトリを並べて置きます）。どれが使うかは導入部の下の表にあります。 |
| ドキュメント | 🟡 | 8 言語の README、フォーマットの説明、ファームウェア基盤のガイド。CI がマニフェストと変更履歴と照合します。 |

## 🎯 概要

* **プロジェクト コンテナ**：`.eh3dproj` パッケージは、`project.json`、`integrity.json`、フォルダー `layers/`・`toolpaths/`・`vision/` を持つ標準の ZIP アーカイブです。書き込みは決定的で（同じ内容なら同じバイト列）、一時ファイル経由で行われます。
* プロジェクトの**メタデータ**：名前、識別子、単位、ワークのゼロ点、レイヤー、工具、ツールパス、基準マーク。セマンティックなフォーマット バージョン（現在 1.0.0）を持ちます。新しいメジャー バージョンは中途半端に解釈せず拒否し、古いものは登録済みの移行が必要です（まだありません）。
* **整合性記録**：各エントリの SHA-256 とサイズ。エントリが変更・欠落・未記載のパッケージは開きません。
* **上限**：パッケージのフォルダーの外へ出る可能性のあるエントリ名は拒否され、大きすぎる、または多すぎるエントリも拒否されます。
* **テレメトリの型**：軸、スピンドル、ステータス ワードから読む機械の状態、重大度（警告または重大。未知のコードは重大扱い）付きの 9 つの GRBL アラーム コード。
* **ビルド テキスト**：実行中のプログラムがどのビルドか（リポジトリ、バージョン、コミット、種類）を、バイナリが持つ小さな JSON で示します。厳格なリーダーとコード `EH3D-BUILD-001` から `EH3D-BUILD-008` があります（[docs/BUILD.md](docs/BUILD.md)）。
* **テーマ**：スイートの配色。テストがすべての文字色と状態色に WCAG のコントラスト チェックを行います。
* **ノードのファームウェア基盤**（`firmware_base/` と `tools/sync_firmware_base.py`）：すべての EH3D ノードが共有する ESP32 ノード ファームウェアの部分（設定ドキュメント、ネットワーク、パネルのサーバー、ユーザーとセッション、ロールバック付き更新、ログ、自己保護、付属のテスト）を、プロジェクト名をプレースホルダーにして 1 か所に置いたものです。各ノードは自分のコピーを持ち、単独でビルドします。ツールが基盤を各ノードに書き込み、コピーのずれを知らせます。
* ワークスペースの**共有クレート**：`eh3d-view`（テーブル上のジョブ、11 のテーマ、8 言語のインターフェースの言葉）、`eh3d-archive`（ZIP アーカイブのジョブ）、`eh3d-bungard-formats`（Excellon、HP-GL、工具テーブル、設定のファイルと Gerber・DXF の外形）、`eh3d-controller`（機械コントローラーのインターフェース、GRBL・Marlin・Klipper（最大ストロークを読み取り可能）と、それらを試す模擬機械。シード値に従ってメッセージを壊すケーブル付き）、`eh3d-filedialog`（開く・保存ウィンドウ）、`eh3d-fleet`（サーバーの機械とステーション）、`eh3d-serverclient`（サーバーへの唯一のクライアント：ログインと更新、コード別のエラーの 8 言語の文、再試行、接続状態、サーバー不在の間に待機する要求のキュー、廃止されたルートに気づく契約キャッシュ、接続のメトリクス、ヘッダー行とバイト列の本文およびプロジェクトストアのタグ規則（`ETag`、`If-Match`、428 と 412 の拒否）、既定でオフの任意の mDNS 検索。設定パネル、セッション一覧、接続バッジは `eh3d-view` にあります）、そして `eh3d-dock`（プロ向けウィンドウのフレーム：ドッキング、フロート、折りたたみ、固定ができるパネル、名前付きワークスペース、データとして宣言するメニューバー、ショートカットを 8 言語で提供。egui による描画は機能 `gui`。ガイドは [docs/DOCKING.md](docs/DOCKING.md)）。三つのキット（`eh3d-i18n`、`eh3d-gui-kit`、`eh3d-cli-kit`：8 言語、ウィンドウの骨組み、コマンドの骨組み。ガイドは [docs/KITS.md](docs/KITS.md)）には、複数のプログラムがそれぞれコピーしていたものをまとめています。 三つのカタログ（`eh3d-tools`、`eh3d-packages`、`eh3d-profiles`：切削工具、部品のパッケージ、メーカーのプロファイル。持ち主がファイルを取り込むまでは空です。ガイドは [docs/CATALOGS.md](docs/CATALOGS.md)）は、各プログラムがそれぞれ自前の表に持っていたものをまとめています。これにより PHOENIX ファミリーのプログラムは、ウィンドウのアクセントに自分の色を使い、最近のプロジェクトをユーザーのフォルダに保存します。`eh3d-gpucanvas` はプログラムの図面向けのグラフィックカード上の 2D キャンバスです（wgpu。ネイティブ、ブラウザーでは WebGL2 または WebGPU）。ウィンドウなしの描画とフレーム時間の計測ができます。ガイドは [docs/GPUCANVAS.md](docs/GPUCANVAS.md)。 `eh3d-update-notice` は新しいバージョンの公開をプログラムに知らせます。利用者が有効にするまで無効で、リリースの署名付き記録を確認し、ダウンロードもインストールもせず、利用者に関する情報を送信しません。ガイドは [docs/UPDATE_NOTICE.md](docs/UPDATE_NOTICE.md)。
* **機械の標準ビュー:** `eh3d_view::views` は、テーブルと機械の空間を上から（正確な平面図：X は右、Y は上、高さは点を動かさない）、正面から（X は右、Z は上）、側面から（Y は右、Z は上）、そして通常の等角ビューで描き、いずれも画面の両軸で同じ縮尺を使い、機械の箱をピクセル領域に余白付きで収めます。`Iso` の投影は変わりません。
* **テーブルの高さとドリルヘッドのノード：** `eh3d-levelling` は機械テーブルの高さマップ（測定点のグリッド、点の間の補間による面、傾きと高低差、ジョブの Z の補正、マップを保存するテキスト形式）を保持し、`eh3d-aux` は EH3D-NODE-BUNGARD-AUX のクライアント（状態、テーブルの測定、MJPEG のカメラ、トークン付きのリクエスト、小さな HTTP クライアント）です。

## 🧩 EH3D での役割

EH3D-COMMON はスイートの土台です。各プログラムはワークスペースから必要なクレートを使います（下の表）。プロジェクト形式は 2 つあります。`.eh3dproj` パッケージと、プログラムごとにブランチを持つ `.eh3d` プロジェクト（`eh3d-project`）です。ノードのファームウェアの土台もここにあり、EH3D のノードはそのコピーを持ちます。

| クレート（`eh3d-`） | 利用するもの（`EH3D-`） |
|---|---|
| archive | BUNGARD-GUI, DRILLPRO |
| attachpanel | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| auxnode | BUNGARD-GUI |
| cli-kit | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, LAB-BRIDGE, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| container | DESIGN-HISTORY, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, SERVER, SUITE-LAUNCHER |
| controller | AUTOLEVEL, PHOENIX-CNC, SERVER |
| corpus | AUTOLEVEL, CORE-LIBS, GERBERVIEWER, ISOCAM, STENCILCAM |
| diagnostic | PHOENIX-PCB, SERVER |
| dock | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| filedialog | PHOENIX-CNC, PHOENIX-PCB |
| fleet | BUNGARD-GUI, DRILLPRO, SERVER |
| formats | BUNGARD-GUI, CORE-LIBS, DRILLPRO, ISOCAM, ROUTEPRO |
| gpucanvas | PHOENIX-PCB |
| gui-kit | AUTOLEVEL, CAM-DEBUGGER, GERBERVIEWER, ISOCAM, STENCILCAM |
| i18n | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, PROJECT-PASSPORT, STENCILCAM, THERMAL-LAB, TOOL-MANAGER, VALIDATION-LAB |
| image | PHOENIX-LASER, VISION-STUDIO |
| inspect | BUNGARD-GUI, SERVER |
| levelling | AUTOLEVEL, BUNGARD-GUI, DRILLPRO, PHOENIX-CNC, ROUTEPRO |
| materials | BUNGARD-GUI, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, SERVER, THERMAL-LAB, TOOL-MANAGER |
| printers, printmaterials | PHOENIX-3DP |
| project | AUTOLEVEL, CAM-DEBUGGER, DESIGN-HISTORY, DRILLPRO, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, PROJECT-PASSPORT, ROUTEPRO, SERVER, STENCILCAM, SUITE-LAUNCHER |
| safepath | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| serverclient | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, DRILLPRO, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, STENCILCAM, TOOL-MANAGER, VISION-STUDIO, WATCH |
| summary | DRILLPRO, PHOENIX-CNC, ROUTEPRO, SERVER |
| tools | TOOL-MANAGER |
| updatenotice | BUNGARD-GUI, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, STENCILCAM |
| view | BUNGARD-GUI, DRILLPRO, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, VISION-STUDIO |

## 🏛️ アーキテクチャ

<p align="center">
  <img src="images/architecture.svg" alt="EH3D-COMMON のアーキテクチャ：誰が使い、何を持ち、何に依存するか" width="100%">
</p>

このリポジトリの各部分の関係：誰が使い、何を持ち、何に依存するか。図は `docs/architecture.json` から描かれ、コードと照合されます。

## ✨ 機能

* **決定的でアトミックな書き込み：** 同じプロジェクトは常に同じバイト列になり、ファイルは一時ファイル経由で書かれるため、書き込みに失敗しても中途半端なパッケージは残りません。
* **読み込み時にすべて検査：** まず名前・数・サイズ、次に整合性記録と各エントリの照合、最後にメタデータ。最初の問題で型付きエラーとともに読み込みを止めます。
* **どのツールでも開ける形式：** 素の ZIP（deflate のみ）と素の JSON で、このクレートなしでも読めます。`docs/FORMAT.md` が文書化された規約です。
* **リーダーの互換性を維持：** 同じメジャー バージョンは未知の項目を無視して読み、新しいメジャー バージョンは拒否します。
* **失われないアラーム コード：** このクレートが知らないコードは `Unknown(n)` として保持され、重大として扱われます。
* **全ノード共通のファームウェア基盤：** 必要が生じた場所で編集し、`import` して他へ `sync` します。CI の `check` がコピーのずれを知らせます。
* **品質アナライザーとヘッドの LED リング：** `eh3d-inspect` は、公差プロファイルに基づいてドリルヘッドのカメラ画像を判定します（穴の有無・真円度・サイズ・位置、工具どおりの幅で均一にくびれのないフライス溝、判定できる品質の画像）。結果は合格・不合格・判定不可です。初期設定では、判定できなかった項目は不合格になります。プロファイルで `fail_on_unknown: false` にすると「判定不可」になります。`eh3d-aux` はカメラ周囲の LED リングのオン・オフ、検査結果の色での表示、画像の取得、サーバーへのプロファイルの引き渡しも行います。
* **新しい形式の診断とコンテナ：** `eh3d-diagnostic` はすべてのリーダーに共通の所見です（安定したコード、重大度、メッセージ、発生場所、JSON 形式と伏せ字形式）。`eh3d-container` はすべてのプロジェクトコンテナが共有するものを持ちます：形式のパラメーター、整合性レコード、正規化 JSON、`EH3D-PKG-001` から `EH3D-PKG-033` までのコードを持つ厳格な名前と ZIP の方針、上限付きのストリーミングリーダー、決定的なストリーミングライター、出力先のアトミックな置き換え（Windows で他のプログラムがファイルを保持している間は少し再試行）。このクレートの `.eh3dproj` 1.0.0 のコードは変わりません。フォルダー `crates/auxnode` はパッケージ `eh3d-aux` です。
* **枝を持つプロジェクトコンテナ（`eh3d-project`）：** プログラムごとに一つの枝（`pcb/`、`cad/`、`3dp/`、`laser/`、`cnc/` など）を持つ一つの `.eh3d` ファイル。任意のメタデータを持つ `common/`、八つの言語のドキュメント用 `docs/`、`.eh3dproj` 1.0.0 パッケージを保持してバイト単位で元通りに返す `manufacturing/`。各プログラムは自分の枝にしか書き込まず、他の枝のバイトは決して変わりません。別の枝から派生した枝は、元が変わると検出され、未知の枝はそのまま保たれます。コード `EH3D-PKG-015` から `EH3D-PKG-033` はこのコンテナのものです。枝とプロジェクト全体は Ed25519（`ed25519-dalek`）で署名できます。鍵はプロジェクトの外にあるファイルで、表示されることもプロジェクトに保存されることもありません。ファイルを開くと、署名ごとに「署名ありで有効」「署名なし」「無効」が分かります。封印にはレコードと検査があり、枝はパスワードで暗号化できます（Argon2id と XChaCha20-Poly1305、新しいクレートなし。ファイルの名前とサイズは見えたままです。`docs/adr/0005-eh3d-branch-encryption.md` を参照）。各プログラムが自分の枝に対して行う処理（保存、開く、報告付きの取り込み、他の枝からの取得、古くなったことの通知）は、モジュール `appbranch` で共有されます。形式は `docs/FORMAT_EH3D.md` にあり、コマンド `eh3d-project info|verify|extract-branch|keygen|protect-key|sign|sign-request|encrypt-branch|decrypt-branch` でファイルの中を見られます。ジョブから何かを作るプログラム（ビューア、ステンシル、アイソレーション、ドリル、外形加工）はモジュール `manufacturing` でジョブを読み、結果を保存します。ウィンドウは書き込みの前に表示する内容（`suiteview`、8 言語の文言は `suitetext`）を共有します。保存では変更のないもの（添付ファイルを含む）を再圧縮せず、新しいファイルのすべての項目を確認してから古いファイルを置き換えます。読み込んだ後に別のプログラムが保存したプロジェクトへの上書きは拒否されます（`EH3D-PKG-025`）。署名の置き換えには本人の同意が必要です（`EH3D-PKG-026`）。秘密鍵はパスワードで保護でき（Argon2id と XChaCha20-Poly1305）、記憶するのは使った鍵のパスだけです（`docs/adr/0004-eh3d-safe-writes-and-keys.md`）。
* **プロジェクトの添付ファイル：** データシート、マニュアル、オフィス文書、プロジェクトや図面、動画、音声など、あらゆるファイルを `.eh3d` に含められます。内容は一度だけ保存され、それを使う設計上の部品（部品番号表記、値、メーカー型番）に結び付けるか、アドレスとハッシュだけのリンクにすることもできます。プログラム、スクリプト、マクロ付き文書、圧縮アーカイブ、コードを実行できるページは危険と印が付き、人が同意した場合にのみ取り出されます。何も実行もダウンロードもしません。添付 1 件は最大 1 GB（変更可能）、プロジェクト全体は 4 GB です。コマンドは `eh3d-project attach`、`attachments`、`extract-attachment`、`detach`。形式は `docs/FORMAT_EH3D.md` と `docs/adr/0003-eh3d-attachments.md` にあります。各プログラムは、下記の「添付ファイル」パネルを組み込むと添付ファイルを表示します。
* **画像リーダー：** `eh3d-image` は PGM と PNG のファイルをグレーレベルとして読み込みます（グレー、カラー、パレット、透過、8 または 16 ビット、透過は白として扱う）。悪意あるファイルが数ギガバイトを要求できないようサイズに上限があり、ボックスフィルターで画像を拡縮し、円盤を描き込めます。レーザー彫刻とフィデューシャル検出は、それぞれのコピーの代わりにこれを使います。
* **作業開始前の確認：** `eh3d-summary` は計画の正確なステップを紙の上でたどり（各軸のステップ ビットと方向ビット、その先を飲み込むリミットスイッチ）、各軸がどこまで動き作業にどれだけかかるかを調べ、モーターが回る前に機械の行程を外れる計画を見つけ、作業の妥当性チェック（単位の間違い、テーブルより大きい、または隅から遠い作業、1 でない倍率）を機械のチューニングから来るしきい値で行い、そのすべてを 8 言語で伝えます。ドリル、ルーター、モダンなインターフェース、サーバーは同じ概要を表示します。
* **基板材料データベース:** `eh3d-materials` は、積層板、プリプレグ、フレックス、メタルコア、PTFE 基板を、各メーカーが公表している値のまま保持します(各レコードはデータシートを明記し、シートに無い値は空のままです)。読み込み時に検査し(一意の識別子、妥当な Dk・Df・Tg・Td)、識別子・メーカー・種類・最小の Tg・Dk・Df で検索でき、公表された周波数の間で Dk と Df を補間します(外挿はしません)。機械プログラムに必要な小さなビューを提供し、参考文書を用途(基板に穴あけ・切削をする CNC、または設計ツール)で分類します。シートが下限値(「280 C 超」)としてしか示していないガラス転移温度は、測定値とは別に保持されます。同じクレートには、CNC ルーターやレーザーで加工する材料のための第二のファミリーがあります(木材、プラスチック、金属、基板素材、紙、革、布、ゴム、フォーム、ガラスの 55 件、名称は 8 言語)。各材料についてレーザーで何ができるか、何ができないかとその理由(PVC、ABS、ポリカーボネート、ビニール、カーボンファイバーなどは背後の危険とともに拒否されます)を示し、ルーターとレーザーの開始値を提供します。開始値は既知の点の間で補間され、外挿はされず、検証済みとも表示されません。ガイドは [docs/MACHINING.md](docs/MACHINING.md) です。エラーコードは `EH3D-MAT-001` から `EH3D-MAT-015` です。
* **3D プリント材料データベース：** `eh3d-printmaterials` は、FDM フィラメントと光硬化樹脂（SLA、DLP、LCD、MSLA）を、各メーカーが公表している値のまま保持します（各レコードは出典を示し、実機で試していないことを明記し、価格は持ちません）。読み込み時に検査し、材料・ノズル・ベッド・充填材・プリンターで検索でき、フィラメントの 1 m あたりの重さ、乾燥、必要な硬化ノズルを答え、樹脂の露光をプリンターと積層ピッチごとに既知の点の間の補間で（外挿はしません）返し、警告は 8 言語です。約 475 本の初期データは、一部が MIT ライセンスの公開データベースに由来します（告知はクレートに含まれます）。エラーコードは `EH3D-PMAT-001`～`EH3D-PMAT-009` です。ガイドは [docs/FILAMENTS.md](docs/FILAMENTS.md) です。
* **3D プリンターカタログ：** `eh3d-printers` は機種ごとに造形サイズ、ノズル、密閉型かどうか、最高温度、多色システム、通信するプログラムの系統、受け付けるファイルを保持します。どの項目にもメーカーの公開ページを付け、実機で確認したものはありません（現時点では Bambu Lab A1、P1P、P1S、Creality 3 機種、Artillery 2 機種。各ページで読んで確認した数値と未確認の数値を区別し、メーカーが公開している場合は最大速度・最大加速度・最大流量も持ちます）。材料データベースから出発点のフィラメント（印刷できないものは理由付き）と、ノズルから計算したプロセスを 8 言語で示します。ガイドは [docs/PRINTERS.md](docs/PRINTERS.md) です。
* **添付ファイルのビューアー:** `eh3d-viewer` は、プロジェクトのデータシート、マニュアル、その他のファイルをプログラム内で表示します。ズームと検索のできる PDF ページ（スクリプトエンジンを持たない PDFium。バージョンと SHA-256 を固定し、プログラムのフォルダーからのみ読み込みます）、画像、テキスト、Markdown、オフィス文書のテキストと表に対応します。プログラム、スクリプト、マクロを含むファイル、圧縮ファイルは警告を表示し、何かがプログラムの外に出る前に確認を求めます。プログラムやスクリプトが起動されることはありません。パネルはフィーチャー `gui`、文言は 8 言語で、各プログラムは下記の添付ファイルパネルを通して表示します。ガイドは [docs/VIEWER.md](docs/VIEWER.md) です。
* **ファイル分類の一本化と「添付ファイル」パネル：** 添付ファイルが何であるか、危険かどうか、ディスク上でどんな名前を持てるかを判断するのは `eh3d-filekind` だけです。プログラム、スクリプト、マクロを含むファイル、圧縮ファイル、HTML、SVG、**そしてスイートが認識できない種類**は、取り出す前や開く前に確認を求めます。`eh3d-attachpanel` は PHOENIX の各プログラムが数行で組み込めるパネルです。プロジェクトの一覧、ファイルやリンクの添付、部品への関連付け、確認してからの取り出しと削除、そして隣にビューアーを、8 言語で備えます。サーバーのトークンを含む設定ファイルはプロジェクトに入れません。ガイドは [docs/ATTACHMENTS_PANEL.md](docs/ATTACHMENTS_PANEL.md) です。パネルの上限はプログラムの設定ファイル（`attachments.max_mb`、`viewer.max_*_mb`）から読み込み、パネルにドロップしたファイルを受け取り、大きなファイルの SHA-256 はウィンドウを止めずに計算します。
* **8 言語：** 共有インターフェース（`eh3d-view`）の文言は、英語、スペイン語、イタリア語、ドイツ語、フランス語、ポルトガル語（ポルトガル）、中国語、日本語で用意されています。コード `pt-br` はポルトガル語、`fr-ca` はフランス語として読まれ、その他の言語のコードは未知として扱われ、プログラムはそれまでの言語を保ちます。

## 🔒 セキュリティと安全

コンテナは他人から送られてくる可能性のあるファイルを読むため、以下の各チェックは悪意のある、または壊れたパッケージへの防御であり、それぞれにテストがあります。

| 脅威 | 防御 |
|---|---|
| パッケージのフォルダーの外へ出る名前（`../x`、`/etc/x`、`C:\x`） | `check_entry_name` が、空・絶対パス・長すぎる名前（240 バイト超）、バックスラッシュ、コロン、制御文字、空・`.`・`..` の要素を、書き込み時と ZIP 内の各名前で再度拒否します |
| zip 爆弾、またはエントリ数が極端に多いパッケージ | エントリは最大 10,000 件、1 件 256 MiB、合計 1 GiB。1 件の読み込みは上限を 1 バイト超えたところで止まります |
| 途中で（偶然または故意に）変更されたエントリ | 各エントリの SHA-256 とサイズを `integrity.json` と比較し、違う・欠けている・未記載のエントリがあればパッケージ全体を拒否します |
| 同名のエントリが 2 つ | 読み込み時は重複として拒否し、書き込み時に置き換えたエントリは 1 つだけ残ります |
| 新しいプログラムのパッケージ | 新しいメジャー バージョンのフォーマットは、中途半端に解釈せず拒否します |
| 矛盾したメタデータ（空の名前、重複した工具 ID、NaN、負の直径、`layers/` の外のレイヤー） | `validate` が書き込み前と読み込み後に動き、無効なプロジェクトは書き込めません |
| unsafe コードなし | クレートは `#![forbid(unsafe_code)]` です |

**防御していないこと：** `.eh3dproj` パッケージは署名も暗号化もされていません。エントリを書き換えられる人は整合性記録も書き換えられるため、検出できるのは破損や事故であり、作成者ではありません。ライブラリは独立したレビューを受けていません。脆弱性は非公開で報告してください（[SECURITY.md](SECURITY.md) 参照）。

## 🔌 インターフェース

| インターフェース | 内容 | 場所 |
|---|---|---|
| Rust API | `Package`（`new`、`add_entry`、`entry`、`entry_names`、`integrity`、`write`、`write_to_path`、`to_bytes`、`read`、`read_from_path`）、`ProjectMetadata`（`new`、`validate`、`to_json`、`read_metadata`）、テレメトリの型、`theme`, `build` | `src/` |
| ファイル形式 | `.eh3dproj`：`project.json`、`integrity.json`、データ フォルダー `layers/`・`toolpaths/`・`vision/` を持つ ZIP | [docs/FORMAT.md](docs/FORMAT.md) |
| エラー | 1 つの `Error` 列挙型：`Io`、`Json`、`Zip`、`UnsupportedFormat`、`MissingEntry`、`Integrity`、`UnsafePath`、`DuplicateEntry`、`TooLarge`、`InvalidMetadata` | `src/error.rs` |
| ファームウェア基盤のツール | `python tools/sync_firmware_base.py check`、`sync`、`import <ノード>`、`status` | [docs/FIRMWARE_BASE.md](docs/FIRMWARE_BASE.md) |
| コマンドライン | `eh3d-project`（`cargo run -p eh3d-project -- --help` で実行） | [docs/FORMAT_EH3D.md](docs/FORMAT_EH3D.md) |

このリポジトリにサーバーはありません。サーバー用のクライアントは `crates/serverclient` です。コマンドライン プログラム `eh3d-project` はネットワーク接続を開きません。製造ブランチと工場向けパッケージのコマンドは次のとおりです（実際の工場で試したものはありません。すべてのコマンドは `--help` で表示されます）：

| コマンド | 内容 |
|---|---|
| `new FILE --name NAME [--units UNITS]` | `.eh3d` プロジェクトを作ります。単位は指定がなければ `millimetres` です。 |
| `fabrication create FILE BRANCH DIR [--replace]` | ブランチと同じ構成のフォルダーから製造ブランチを作ります。`BRANCH` は `code`, `firmware`, `assembly`, `test`, `production`, `product` のいずれかで、`production` には `lots/<lot>/...` を置きます。既存のブランチや内容の異なるロットを上書きするには `--replace` が必要です。リンク、秘密鍵、`.env` ファイル、パスワードやトークンを含むファイルは、ファイル名と理由を示して拒否します。`code` の `src/` 以下では、バージョン管理、ビルド出力、依存関係のフォルダーを除き、その一覧を表示します。ゼロバイトを含むファイル（ファームウェアイメージ）では、PEM 鍵は完全なブロック（ヘッダー、base64 の本体、`END` 行）の場合にのみ鍵とみなします。そのため、TLS ライブラリが文字列として持つヘッダーは受け付けます。 |
| `fabrication list FILE [--json]` | プロジェクトにある製造ブランチを一覧表示します。ファイル数、暗号化の有無、インベントリ、ロットを示します。 |
| `fabrication validate FILE` | プロジェクトとこれらのブランチを検査し、`VALIDATE=PASS` または `VALIDATE=FAIL`（終了コード 2）で終わります。暗号化されたブランチの中は調べません。 |
| `profiles [NAME]` | エクスポート プロファイル（`pcb-fab`, `assembly`, `ems`, `developer`, `return`）を JSON で表示します。編集して `--profile-file` で渡せます。 |
| `export FILE OUT (--profile NAME \| --profile-file FILE)` | 工場、仕入先、開発者向けの新しいファイルを書き出し、`--key KEYFILE` で署名します。元のファイルは変わらず、既存のファイルは置き換えません。`--yes` がなければ、外に出るものを一覧表示するだけです。`--include` と `--exclude` でブランチを変えます。`code`、`cad`、`origin/` フォルダーは、`developer` を除き `--mark` を指定した場合にのみ出ます。`--revision` と `--created` は `common/release.json` に記録され、`--sign-branches` は途中で署名を失ったブランチに署名し直します。検証に通らない元ファイル、秘密鍵、`.env` ファイル、パスワードやトークンを含むファイル(ファイル名と理由を表示)、インベントリのないファームウェア イメージ、`production` 内の個人情報は拒否し、コピーレフトや不明なライセンスは警告します。 |
| `sign-request REQUEST --key KEYFILE [--source FILE] [--out FILE] [--password-stdin] [--yes]` | サーバーが準備したパッケージ（`export/prepare` の応答）を所有者のコンピューターで署名します。秘密鍵はコンピューターの外に出ません。署名するのはパッケージのレコードだけで、要求の対象となった鍵でのみ署名します。`--yes` がなければ、署名される内容を表示するだけです（終了コード 3）。`export/sign` に返す応答は標準出力または `--out` に書き出します。[docs/SIGN_REQUEST.md](docs/SIGN_REQUEST.md) を参照してください。 |
| `import-results FILE RESULTS [--pubkey KEY.pub]... [--accept-unsigned] [--replace] [--yes]` | 同じプロジェクトの `return` パッケージのロットを、バイト単位でそのまま `production` に取り込みます。`--yes` がなければ、署名、ユニット、メモを表示するだけです。ファイルの署名、またはすべてのロットの署名が `--pubkey` の鍵で検証できない結果は拒否します。`--accept-unsigned` を指定するとそのまま取り込み、その旨を表示します。内容の異なる同じロットがある場合は `--replace` が必要です。人の名前、メール アドレス、電話番号は拒否します。プロジェクトの署名は削除されるので、署名し直してください。 |

```text
eh3d-project new product.eh3d --name "My product"
eh3d-project fabrication create product.eh3d code code/
eh3d-project fabrication list product.eh3d
eh3d-project export product.eh3d factory.eh3d --profile ems
eh3d-project export product.eh3d factory.eh3d --profile ems --key owner.key --yes
eh3d-project import-results product.eh3d return.eh3d --pubkey factory.pub --yes
```

終了コード：0 完了、1 失敗、2 使い方の誤りまたは検証不合格、3 同意の不足（`--yes`、`--replace`）。検証に通らない署名は拒否しますが、署名のないファイルや、指定していない鍵で署名されたファイルは受け付けます。署名の行を確認してください。メモは自由記述で、どの検査でもすべての名前は見つけられないため、メモを読んでください。

## ⚙️ 設定

ライブラリには設定ファイルがありません。上限はコード内の定数で、パッケージに何を入れられるかが分かるようにここに載せています。フォーマット バージョンはファイルの一部であり、設定ではありません。

| 値 | 上限 | 場所 |
|---|---|---|
| パッケージ内のエントリ数 | 1 〜 10,000 | `src/container.rs` の `MAX_ENTRIES` |
| 1 エントリのサイズ | 最大 256 MiB（268,435,456 バイト） | `MAX_ENTRY_BYTES` |
| 全エントリの合計サイズ | 最大 1 GiB | `MAX_TOTAL_BYTES` |
| エントリ名の長さ | 1 〜 240 バイト | `check_entry_name` |
| データ フォルダー | `layers/`、`toolpaths/`、`vision/` のみ | `src/project.rs` の `DATA_FOLDERS` |
| フォーマット バージョン | 1.0.0（同じメジャーは読み、新しいメジャーは拒否） | `FORMAT_VERSION` |
| 工具の直径 | 有限で 0 より大きい | `ProjectMetadata::validate` |

ファームウェア基盤には独自の設定ドキュメント（`node_settings.hpp`、`config_common.hpp`）があります。その値は各ノードのもので、EH3D-NODE-BUNGARD の README に説明があります。

## 🚀 クイックスタート

安定版の Rust ツールチェーン（1.89 以降）が必要です。

```rust
use eh3d_common::{Package, ProjectMetadata};

fn main() -> eh3d_common::Result<()> {
    let mut package = Package::new(ProjectMetadata::new("Test board"));
    package.add_entry("layers/top.gbr", b"G04 test*".to_vec())?;
    package.write_to_path(std::path::Path::new("board.eh3dproj"))?;
    let again = Package::read_from_path(std::path::Path::new("board.eh3dproj"))?;   // すべてのエントリを検査
    println!("{} data entries", again.entry_names().count());
    Ok(())
}
```

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
python -I tools/ci_validate.py
python -I tools/sync_firmware_base.py check
```

## 🧪 テスト

テストは 1620 件です（`cargo test --workspace`、CI では Windows と Linux で実行）。モジュール内が 26 件（メタデータとその検証、アラーム コードと機械の状態、配色と WCAG コントラスト、ビルド テキスト（形式、拒否、コード））、コンテナが 35 件（うち 14 件はフォーマットの現在の挙動を記録します：エントリの順序、正確な JSON、ZIP フラグ、19 個の破損パッケージに対する判定。残りはメモリとファイルでの往復、同じ内容なら同じバイト列、整合性記録、変更されたエントリ、変更されたサイズ、未記載のエントリ、欠けたエントリ、編集されたメタデータ、パッケージでないファイル、危険・悪意あるエントリ名、置き換えられたエントリ、無効なプロジェクト、そしてフォーマットの説明とコードの照合）です。CI は `cargo fmt --check`、警告をエラーとする `cargo clippy`、`python -I tools/ci_validate.py`（マニフェスト、バージョン、変更履歴、8 つの README）、`tools/sync_firmware_base.py check`（ファームウェア基盤のコピー）も実行します。ファームウェア基盤のホスト テスト（`firmware_base/tests/`）は、ここではなく EH3D-NODE-BUNGARD の中で動きます。三十一の共有クレートがさらに 1559 件を加えます：作業アーカイブ（8）、HP-GL の円弧・円・スケーリングと Gerber・DXF の外形を含む Bungard 機械のファイルと、相対モード、および推定した形式や実行しないコマンドの通知（99）、スクリプト化した回線上の機械コントローラー（214）、シーン、ビュー、テーマ、八言語のインターフェースの言葉（92）、開く・保存ウィンドウ（7）、サーバーの機械とステーション（8）、テーブルの高さマップ（17）、ドリルヘッドのノードのクライアント（LED リングと画像を含む、11）、PGM と PNG の画像リーダー（7）、作業前のドライランと概要（23）、品質アナライザー（45）：穴、フライス溝、画像の品質、プロファイル、判定、そしてコンテナ形式が共有する部品：完全性レコード、内容ハッシュ、名前の規則、正規化 JSON、そして厳格な方針を持つ汎用のリーダーとライター、`EH3D-PKG` コード、アトミックな置き換え（89 件）、枝を持つ `.eh3d` プロジェクトコンテナ：レコード、参照、権限、封印、署名、壊れたファイル、添付ファイル、コマンドライン（160 件）、そしてサーバーのクライアント：ログインと更新、コード別の拒否と 8 言語の文、間隔を延ばす再試行、接続状態、決して表示されないトークン（173 件）、そしてドッキングフレーム：レイアウトとその修復、ドラッグの幾何、テキスト形式とワークスペース、ショートカットとメニュー、各分野の提案、egui による描画（136 件）。共通の診断（6 件）、材料データベース（基板と加工、104 件）、3D プリント材料データベース（40 件）も同じ合計に含まれます。3D プリンターカタログ（26 件）も加わります。添付ファイルのビューアーのテストは 64 件です。ファイル分類のテストは 18 件、添付ファイルパネルは 18 件です。ファイルの安全な読み込みは 49 件、非公開サンプルの補助は 14 件です。言語・ウィンドウ・コマンドラインの三つのキットは 50 件（6、25、19）です。 三つのカタログは 61 件（21、19、21）です。グラフィックカードのキャンバスには 6 件あり、ウィンドウなしで描画して読み戻します。任意の機能を有効にするとさらに 66 件が加わり、すべて CI で実行されます：クライアントの mDNS 解決（クライアントのテストは合計 194 件）、ドッキングフレーム（合計 170 件）、ビューアー（66 件）、添付ファイルパネル（22 件）、サーバーパネル（ビューのクレートのテストは合計 97 件）の egui 描画です。ビューアーのテストのうち 4 件は実際の PDF ライブラリを使います。件数は Windows で測定したもので、ほかに 4 件が ignored と指定されており、Linux ではモジュール内が 1 件多くなります。

## 🏗️ ビルドとリリース

バージョンは `Cargo.toml` と `eh3d.project.json` にあり、各バージョンには [CHANGELOG.md](CHANGELOG.md) の項目があります。リリースは GitHub で公開されます。ライブラリはこのリポジトリから Rust クレートとして利用し、crates.io にはありません。

## 📂 リポジトリの構成

<p align="center">
  <img src="images/repository-structure.svg" alt="EH3D-COMMON のリポジトリ構成" width="100%">
</p>

<details>
<summary>ツリーのテキスト版</summary>

```text
EH3D-COMMON/
├── src/
│   ├── container.rs                             パッケージ：読み書き、整合性、上限
│   ├── project.rs                               メタデータとその検証
│   ├── telemetry.rs                             軸、スピンドル、状態、アラーム コード
│   ├── build.rs                                 どのビルドが動くか：リポジトリ、バージョン、コミット、種類を小さな JSON で
│   └── theme.rs error.rs lib.rs                 コントラスト付きの配色、エラー、クレートのルート
├── crates/                                      共有クレート：表示、ZIP、機械ファイル、コントローラー、ヘッド、品質解析、画像、概要
├── firmware_base/
│   ├── core/                                    ハードウェア非依存：設定、認証、ネットワーク計画
│   ├── main/                                    ESP-IDF コード：ネットワーク、保存、パネル API
│   ├── tests/                                   上記すべてのホスト テスト
│   ├── tools/                                   パネルのパッケージ化、無視された sdkconfig 行の一覧
│   └── manifest.json                            どのファイルをどのノードへ送るか
├── tests/                                       パッケージ：往復、変更・欠落・未記載のエントリ、危険な名前
├── examples/                                    共有ビルド テキストの使い方
├── docs/                                        形式、ファームウェア基盤、2 つの図のデータ
├── tools/                                       CI と README のチェック、ファームウェア基盤の同期、図のツール
├── images/                                      バナーとアーキテクチャ・リポジトリ構成の図
├── .github/                                     CI とリリースのワークフロー、Issue と PR のテンプレート
├── eh3d.project.json                            マニフェスト：バージョン、役割、成熟度、ビルドコマンド
├── Cargo.toml Cargo.lock                        Rust パッケージと固定された依存関係
├── rust-toolchain.toml                          固定されたRustツールチェーン
├── test.sh test.bat                             Rust の CI の検査を手元で実行
├── CHANGELOG.md                                 各バージョンの変更点
├── SECURITY.md SUPPORT.md                       脆弱性の報告方法と問い合わせ先
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   貢献方法、行動規範、ライセンス
```

</details>

## 🗺️ ロードマップと既知の制限

**現時点で分かっている制限**

* プロジェクト形式はコンピューター上でしか試しておらず、実機では一度もありません。
* `.eh3dproj` パッケージは署名も暗号化もされておらず、ライブラリは独立したレビューを受けていません。
* 1.0.0 が最初のフォーマットなので、移行はありません。
* ファームウェア基盤は基板で動いたことがありません。
* ライブラリは crates.io では公開していません。

**次のステップ**

* スイートの最初のプログラムに、これでプロジェクトを開いて保存させる（まず EH3D-CORE-LIBS）。
* すべてのノードにあるファームウェア基盤のコピーが同一のままか確かめる。
* パッケージに任意の署名が必要かを決める。

## 🌍 言語

README とテキストは、英語、スペイン語、フランス語、イタリア語、ドイツ語、中国語、日本語、ヨーロッパポルトガル語で提供されています。

## 🔗 関連プロジェクト

* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS)：パーサー（Excellon、Gerber、G コード）、ラスター・ジオメトリ・CAM のライブラリ、Gerber と Excellon のライター
* [EH3D-NODE-BUNGARD](https://github.com/JuanenRac/EH3D-NODE-BUNGARD)：ファームウェア基盤のコピーを持つ最初のノード
* [EH3D-SERVER](https://github.com/JuanenRac/EH3D-SERVER)：ファミリーの中心。このリポジトリの要約・検査・診断のクレートを使い、プロジェクトコンテナはまだ使っていません
* [EH3D-PHOENIX-PCB](https://github.com/JuanenRac/EH3D-PHOENIX-PCB)：ファミリーの設計ツール。兄弟の [EH3D-VALIDATION-LAB](https://github.com/JuanenRac/EH3D-VALIDATION-LAB) と [EH3D-PHOENIX-CAD](https://github.com/JuanenRac/EH3D-PHOENIX-CAD) があり、独自のプロジェクト形式を `eh3d-container` の上に作り、すべての失敗を `eh3d-diagnostic` で報告します
* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS)：スイートのドキュメント ハブとプロジェクト マップ
* [HYDRA-UMC](https://github.com/JuanenRac/HYDRA-UMC)：スイートが将来その機械を動かす予定のロボティクス プラットフォーム

## 📚 ドキュメント

* [プロジェクト形式](docs/FORMAT.md)：エントリ、メタデータ、整合性記録、リーダー向けのルール。
* [ファームウェア基盤](docs/FIRMWARE_BASE.md)：何を共有するか、どう同一に保つか、ノードの追加方法。
* [変更履歴](CHANGELOG.md)
* [クレートの使い方](docs/CONSUMING.md)：隣のフォルダー、パスとバージョンの行、フィーチャー、CI がビルドに使うタグ。
* [ファイルリーダーのエラー](docs/FORMAT_ERRORS.md)：ドリルファイル、プロット、図面のリーダーが返す、行と列つきの安定したコード。
* [サーバーのクライアント](docs/SERVER_CLIENT.md)：ログインと更新、コード別のエラーの 8 言語の文、再試行、接続状態、設定キー、各プログラムの移行手順。
* [サーバーのパッケージへの署名](docs/SIGN_REQUEST.md)：`eh3d-project sign-request` は EH3D-SERVER が署名を求める内容を所有者のコンピューターで署名します。ウィンドウを持つプログラムの手順。
* [ビルド テキスト](docs/BUILD.md)：プログラムがどのビルドかを示すために持つ小さな JSON、組み込み方、コード。
* [機械コントローラー](docs/CONTROLLERS.md)：制御対象（GRBL、Marlin、HTTP 経由の Klipper）、何も接続せずに試すための模擬機械と障害つきケーブル、エラー番号、応答が途絶えた機械を各コントローラーがどう停止するか。

## 🤝 コントリビュートとコミュニティ

* プルリクエストの前に `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`python -I tools/ci_validate.py`、`python -I tools/sync_firmware_base.py check` を実行し、すべて通してください。[CONTRIBUTING.md](CONTRIBUTING.md) と[行動規範](CODE_OF_CONDUCT.md)を参照してください。
* README は 8 言語あります。文章を変更するときは 8 つのファイルすべてを変更し、2 つの図は `docs/architecture.json` と `docs/structure.json` から `tools/make_architecture.py` と `tools/make_structure.py` で描画します。
* ファームウェア基盤の変更は、いずれかのノードで行い、`tools/sync_firmware_base.py import` で取り込み、他のノードへ同期します。コピーを手で編集してはいけません。
* 脆弱性は非公開で報告してください：[SECURITY.md](SECURITY.md)。質問、アイデア、報告：electrohobby3d@gmail.com（[SUPPORT.md](SUPPORT.md)）。

## 👤 作者

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 ライセンス

ソフトウェア：GPL-3.0-or-later。[LICENSE](LICENSE) を参照。スイートのハードウェア設計には CERN OHL-S を使います。
