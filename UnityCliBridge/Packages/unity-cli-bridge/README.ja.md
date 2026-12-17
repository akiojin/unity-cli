# Unity CLI Bridge

`unity-cli` 自動化ワークフロー向けの Unity エディタ連携パッケージです。

本パッケージは、GameObject のコンポーネント列挙・追加・削除・変更などのエディタ操作を `unity-cli` が利用する Unity TCP コマンドとして提供します。

## 対応 Unity バージョン

- Unity 6
- Unity 2022.3 LTS

## インストール

- Unity Package Manager で「Add package from Git URL...」を選択します。
- 次の URL（UPM サブフォルダ指定）を使用します。

```
https://github.com/akiojin/unity-cli.git?path=UnityCliBridge/Packages/unity-cli-bridge
```

## 特長

- コンポーネント操作: GameObject 上のコンポーネントの追加・削除・変更・一覧取得。
- 型安全な値変換: Vector2/3、Color、Quaternion、enum などの Unity 型をサポート。
- CLI/TCP コマンド向けに拡張可能なエディタハンドラ群。

## プロジェクト設定

接続先は **Project Settings → Unity CLI Bridge** で設定します。
Unity は `unityHost` と `port` を `ProjectSettings/UnityCliBridgeSettings.asset` に保存します。

廃止予定の `UnityCliBridgeSettings.Load()` は、明示的に呼び出すと従来どおり
`ProjectSettings/UnityCliBridgeSettings.json` を読み込みます。CLI は
`tokenBudget`、`searchDefaults`、`writePolicy`、`storePath` を参照しません。
このファイルで CLI の書き込みを制限することはできません。
`CSharpTextFilter` と `PathPolicy.IsAllowedWritePath` も廃止予定です。
既存の JSON を削除する前に、独自の拡張から参照していないか確認してください。

## ディレクトリ構成

- `Editor/`: CLI コマンドハンドラやエディタロジック。
- `Tests/`: エディタ用テスト。
- `README.md` / `README.ja.md`: パッケージ概要と利用方法。

## ライセンス

MIT

## ライセンス帰属表示

本パッケージを再配布したり公開プロジェクトに含める場合、MIT ライセンスでは著作権表示と許諾表示の同梱が求められます。テンプレート付きの帰属表示ガイドがリポジトリルートの [`ATTRIBUTION.md`](../../../../ATTRIBUTION.md) にあります。

帰属表示の記載例:

```
本製品には akiojin が開発したソフトウェアが含まれています。
unity-cli - https://github.com/akiojin/unity-cli
MIT License に基づきライセンスされています。
```

## リポジトリ

GitHub: https://github.com/akiojin/unity-cli
