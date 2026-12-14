# unity-cli

[English](README.md) | [日本語](README.ja.md) | [中文](README.zh.md) | [Français](README.fr.md) | [Italiano](README.it.md) | [Español](README.es.md)

`unity-cli` ist eine Rust CLI, mit der Claude Code den Unity Editor direkt uber TCP steuern kann.
Es ist der Nachfolger von [`unity-mcp-server`](https://github.com/akiojin/unity-mcp-server) und wurde von Node.js + MCP auf einen nativen Binary Workflow umgestellt.

## Warum unity-cli

- Unity aus Claude Code mit fokussierten Skills und typed Befehlen steuern.
- 144 Runtime Unity Tool APIs und 11 Reference Cache Tools fur Szene, Assets, Code, Tests, UI und Editor nutzen.
- Einzelnes Binary mit schnellem Start und geringem Overhead.

## Funktionen seit v0.13

Die [ausfuhrbaren Tool Beispiele](README.md#v013v015-executable-examples) umfassen:

- PlayMode Testergebnisse uber Domain Reload; Tastatur/Gamepad Halten, Maus/Touch Simulation, Input Sequenzen und InputAction Benachrichtigungsprufungen.
- MP4, WebM und PNG Frame Sequenz Aufzeichnung sowie Method Hot Reload Vorschauen.
- Timeline Asset/Track/Clip Bearbeitung, Lighting/NavMesh/NavMeshSurface/Occlusion Bake Jobs und standalone Player Builds mit Status Abfrage.

Beginnen Sie mit `unity-playmode-testing` fur Runtime/Input/Capture/Hot Reload, mit `unity-asset-management` fur Timeline und mit `unity-editor-tools` fur Build/Bake Jobs. Paket und Szenen Voraussetzungen stehen bei jedem Beispiel.

## Architektur

```text
Claude Code
  -> Skills (on demand)
  -> unity-cli
  -> Unity Editor (TCP bridge)
```

Einige Code Tools (`read`, `search`, `find_symbol`, `find_refs` usw.) laufen lokal ohne Unity Verbindung.

## Einstieg

### Editor Kompatibilitat

Die Bridge benotigt Unity 2022.3 oder neuer. Die macOS Matrix umfasst
2022.3.62f3, 6000.0.84f1, 6000.3.25f1, 6000.4.11f1, 6000.5.3f1,
6000.6.3f1, 6000.7.0a2 und 6000.7.0b2 (Abnahme E2E: PASS am 2026-09-30). Prufen Sie die
[Testdaten und Ergebnisse](docs/editor-compatibility.md), bevor Sie eine Version wahlen.
Der Unity 6000.7 Editor lauft auf Mono; CoreCLR Player Builds sind nicht Teil dieser Matrix.
Windows Baseline und All Tools Prufungen bestanden auf 6000.3.28f1, 6000.6.8f1 und Unity 7.0 Alpha 7000.0.0a16 gegen den aktualisierten Source am 2026-11-10.
Letzterer fuhrt den Editor auf CoreCLR; die verlinkten Windows Ergebnisse nennen den genauen Alpha Build, die Pakete und den gepruften Umfang.

### Installation oder Aktualisierung mit einem LLM Agenten

Am einfachsten ist es, darum zu bitten. Offnen Sie Claude Code, Codex oder einen anderen
Coding Agenten in Ihrem Unity Projekt und sagen Sie:

> Richte akiojin/unity-cli ein

Diese eine Bitte genugt. Der Agent liest diesen Abschnitt (oder mit dem unten genannten
Plugin den Skill `unity-cli-usage`) und fuhrt diese Schritte selbst aus:

1. Wenn `unity-cli` nicht im `PATH` ist, das Quick Install Skript ausfuhren, ohne einen
   manuellen Schritt zu verlangen:
   - macOS / Linux: `curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | sh`
     (`~/.local/bin/unity-cli` verwenden, wenn `~/.local/bin` nicht im `PATH` ist)
   - Windows (PowerShell): `irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex`
     (eine neue Shell offnen, damit der aktualisierte Benutzer `PATH` gilt)
2. Vor Anderungen am Projekt dem Benutzer mitteilen, dass setup `Packages/manifest.json`
   bearbeitet (fugt die OpenUPM scoped registry und `com.akiojin.unity-cli-bridge` in der
   CLI Version hinzu) und bei Projekten, die nur das alte Input verwenden,
   `activeInputHandler` in `ProjectSettings/ProjectSettings.asset` auf Both setzt.
3. Im Wurzelverzeichnis des Unity Projekts `unity-cli --output json setup --launch-editor`
   ausfuhren. `ok: true` bedeutet, dass der Editor fur dieses Projekt auf `ping` geantwortet
   hat. Bei `ok: false` dem Hinweis `editor.hint` folgen (der erste Import kann mehrere
   Minuten dauern; `setup` erneut ausfuhren, um weiter zu warten).
4. `unity-cli lsp install` ausfuhren, danach `unity-cli lsp doctor`, und
   `binaryExists: true` bestatigen. Die C# Bearbeitungswerkzeuge benotigen den LSP.
5. Mit `unity-cli system ping` prufen. Bei einem Fehler `unity-cli doctor --output json`
   ausfuhren und dem `diagnosis` Code folgen.

Fur mehr Kontrolle (vorhandene Installation aktualisieren, fixierte Versionen, Bridge Paket
auf der CLI Version halten) verwenden Sie stattdessen den vollstandigen Prompt.

Kopieren Sie diesen Prompt in Claude Code, Codex oder einen anderen Coding Agenten,
der in Ihrem Unity Projekt geoffnet ist. Fuhren Sie denselben Prompt spater erneut aus,
um CLI und Unity Bridge Paket gemeinsam zu aktualisieren:

```text
Installiere oder aktualisiere unity-cli fur dieses Unity Projekt, halte das Unity Bridge
Paket auf derselben Version wie die CLI und verbinde es mit dem Unity Editor.

1. Erkenne mein Betriebssystem (macOS, Linux oder Windows).
2. Wenn `unity-cli` noch nicht im PATH ist, fuhre das offizielle Quick Install Skript aus:
   - macOS / Linux: curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | sh
   - Windows (PowerShell): irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex
3. Wenn `unity-cli` bereits im PATH ist, aktualisiere es stattdessen auf das neueste Release.
   Wenn UNITY_CLI_NO_AUTO_UPDATE=1 oder UNITY_CLI_VERSION gesetzt ist, habe ich die Version
   absichtlich fixiert: aktualisiere nicht, sag es mir und frage zuerst. Andernfalls ermittle,
   wo die Binardatei tatsachlich liegt (Symlinks folgen), und aktualisiere sie auf dem Weg,
   auf dem sie installiert wurde:
   - Quick Install (verwaltete Kopie unter ~/.unity/tools): unity-cli cli install
   - Homebrew: brew upgrade akiojin/tap/unity-cli
   - Alles andere (cargo install, manueller Download): sag mir, wie es installiert wurde,
     und frage, bevor du etwas anderst.
4. Prufe, dass `unity-cli --version` uber den PATH funktioniert. Wenn es unter macOS / Linux
   nicht gefunden wird, fuge ~/.local/bin fur diese Shell zum PATH hinzu und nenne mir die
   Zeile fur mein Shell Profil. Unter Windows offne eine neue Shell, damit der aktualisierte
   Benutzer PATH gilt.
5. Bevor du mein Projekt anderst, sage mir, dass setup Packages/manifest.json bearbeitet
   (fugt die OpenUPM Scoped Registry und com.akiojin.unity-cli-bridge in der CLI Version hinzu)
   und bei Projekten nur mit dem alten Input Manager activeInputHandler in
   ProjectSettings/ProjectSettings.asset auf Both setzt. Warte auf meine Bestatigung.
6. Fuhre im Unity Projektstamm aus: unity-cli --output json setup --launch-editor
   Wenn das JSON ok: false enthalt, folge editor.hint (der erste Import kann einige
   Minuten dauern; fuhre setup erneut aus, um weiter zu warten).
7. Installiere den C# LSP, den die C# Bearbeitungswerkzeuge benotigen: unity-cli lsp install
   Fuhre danach aus: unity-cli lsp doctor
   Bestatige, dass binaryExists true ist.
8. Prufe die Bridge Version mit: unity-cli --output json bridge status
   - Wenn source registry ist und versionCheck.status (hier oder im setup Bericht) mismatch ist:
     sag mir, dass dies die Zeile com.akiojin.unity-cli-bridge in Packages/manifest.json auf
     die CLI Version andert, und warte auf meine Bestatigung. Fuhre dann unity-cli bridge upgrade
     aus und lass den Unity Editor das Paket neu importieren.
   - Wenn source custom oder embedded ist (Git URL, lokaler Pfad oder eine Kopie unter
     Packages/) oder versionCheck.status unknown ist: nicht umschreiben. Melde mir stattdessen
     source und beide Versionen.
9. Prufe die Verbindung mit: unity-cli system ping
   Bestatige, dass versionCheck.status match ist (CLI und Bridge haben dieselbe Version).
10. Wenn ein Schritt fehlschlagt, fuhre aus: unity-cli doctor --output json
   Melde den diagnosis Code und folge dessen Hinweis, bevor du es erneut versuchst.
```

**Claude Code Plugin**: Installieren Sie das `unity-cli` Plugin aus dem Claude Code
Marketplace, damit der Agent die Unity Workflow Skills nutzen kann:

```bash
/plugin marketplace add akiojin/unity-cli
```

Das Plugin liefert Skills; Binary und Unity Bridge werden bei Bedarf eingerichtet.
Wenn eine Aufgabe Unity benotigt und `unity-cli` fehlt, lasst der Skill
`unity-cli-usage` den Agenten das Quick Install Skript und danach `unity-cli setup`
in Ihrem Unity Projekt ausfuhren (er informiert Sie, bevor `Packages/manifest.json`
geandert wird).

**Codex Skills**: Wenn Sie dieses Repository mit Codex verwenden, sind Skills uber
`.agents/skills/` verfugbar (Symlinks zur Plugin Quelle, auch uber `.claude/skills/`).
Es ist keine zusatzliche Einrichtung erforderlich — klonen Sie einfach das Repository.

### Manuelle Installation

#### Quick Install (empfohlen)

macOS (Apple silicon / Intel) und Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex
```

Beide Installer laden das Release Binary in das verwaltete Layout
`~/.unity/tools/unity-cli/{rid}/` und prufen es vor der Installation gegen die
Release `SHA256SUMS`; bei abweichender Prufsumme wird die Installation abgebrochen und
das vorhandene Binary bleibt unverandert. `install.sh` legt einen Symlink unter
`~/.local/bin/unity-cli` an; `install.ps1` fugt das verwaltete Verzeichnis zum Benutzer
`PATH` hinzu. Mit `UNITY_CLI_VERSION=v0.22.0` fixieren Sie ein Release. Nach der
Erstinstallation pruft die CLI im Hintergrund automatisch auf Updates, und jedes Update
wird gegen dieselben Prufsummen verifiziert.

Die Installer richten nur die CLI ein. Die C# Bearbeitungswerkzeuge benotigen zusatzlich den C# LSP; installieren Sie ihn mit `unity-cli lsp install`, wie unten unter "Projekt Einrichtung" beschrieben.

Wenn `~/.local/bin` nicht im PATH ist, fugen Sie Folgendes zu Ihrem Shell Profil hinzu
(z. B. `~/.zshrc` oder `~/.bashrc`):

```bash
export PATH="$HOME/.local/bin:$PATH"
```

Um Auto Updates zu deaktivieren, schalten Sie im Unity Editor unter Project Settings > Unity CLI Bridge **Auto-update unity-cli** aus. Die Einstellung liegt in den EditorPrefs (Schluessel `UnityCli.Cli.AutoUpdate`), gilt also fuer alle Projekte auf diesem Rechner und wird nicht ueber die Versionsverwaltung geteilt. `UNITY_CLI_NO_AUTO_UPDATE=1` deaktiviert Auto Updates unabhaengig von dieser Einstellung. `unity-cli cli doctor` zeigt den wirksamen Wert und seine Herkunft (`autoUpdate`).

Schlaegt eine Update-Pruefung fehl (zum Beispiel, wenn das Limit der nicht authentifizierten GitHub API von 60 Anfragen pro Stunde aufgebraucht ist), gibt die CLI eine Warnung auf stderr aus und versucht es etwa 10 Minuten spaeter erneut. Setzen Sie `GITHUB_TOKEN` oder `GH_TOKEN`, um die Anfrage zu authentifizieren. Konnte das neueste Release nicht geprueft werden, melden `unity-cli cli doctor` und `unity-cli lsp doctor` `updateAvailable: null` und den Grund in `latestError`.

#### Paketmanager

```bash
brew install akiojin/tap/unity-cli     # macOS / Linux (Homebrew)
```

Homebrew-Installationen werden mit `brew upgrade` aktualisiert.
Das Windows-winget-Paket ist noch nicht veroffentlicht (#537); nutzen Sie bis dahin
den obigen PowerShell-Quick-Install-Befehl.
Unter Intel macOS laden Reference Embeddings (`unity-cli reference embed-build` / `embed-search`) ONNX Runtime
dynamisch; die Homebrew Formula installiert `onnxruntime`, andernfalls fuhren Sie
`brew install onnxruntime` aus oder setzen `ORT_DYLIB_PATH`.

#### Releases oder cargo install

Installieren Sie das veroffentlichte Crate von crates.io. Der Release Workflow
veroffentlicht es mit `cargo publish`:

```bash
cargo install unity-cli
```

Sie konnen auch das neueste Binary von [GitHub
Releases](https://github.com/akiojin/unity-cli/releases) herunterladen oder
aus einem lokalen Checkout installieren:

```bash
git clone https://github.com/akiojin/unity-cli.git
cd unity-cli
cargo install --path .
```

#### Projekt Einrichtung

Projekt Einrichtung mit einem Befehl (Binary Prufung → Bridge Installation → Editor Verbindung):

```bash
cd /path/to/YourUnityProject
unity-cli --output json setup --launch-editor
```

`setup` fugt die OpenUPM Scoped Registry und `com.akiojin.unity-cli-bridge`
(auf die CLI Version fixiert) zu `Packages/manifest.json` hinzu, startet optional den
Unity Hub Editor des Projekts, wartet auf die Bridge und gibt einen JSON Bericht zuruck.
`unity-cli bridge install | upgrade | status` verwalten das Paket einzeln; `install` ist
idempotent, und `setup` / `system ping` melden einen `versionCheck`, wenn sich CLI und
Bridge Version unterscheiden. Nutzt das Projekt nur den alten Input Manager und ist der
Editor geschlossen, setzt `install` zusatzlich `activeInputHandler` in
`ProjectSettings/ProjectSettings.asset` auf Both, damit die Input System Abhangigkeit
ohne blockierenden Neustart Dialog importiert wird.

Bridge Paket auf Unity Seite, manuelle Alternativen (eine Option wahlen):

**OpenUPM**:

```bash
openupm add com.akiojin.unity-cli-bridge
```

**Git URL** (Unity Package Manager):

```text
https://github.com/akiojin/unity-cli.git?path=UnityCliBridge/Packages/unity-cli-bridge
```

Die C# Bearbeitungswerkzeuge (`write_csharp_file`, `create_csharp_file`, `apply_csharp_edits`, `rename_symbol`, `replace_symbol_body`, `insert_before_symbol`, `insert_after_symbol`, `remove_symbol`) benotigen den C# LSP, der separat installiert wird. Installieren Sie den LSP unabhangig von der Installationsart der CLI einmal pro Rechner und prufen Sie, dass `lsp doctor` `binaryExists: true` meldet:

```bash
unity-cli lsp install
unity-cli lsp doctor
```

#### Release-Kandidaten (RC)

Jeder Push auf `develop` veroffentlicht ein Prerelease `vX.Y.Z-rc.N` auf [GitHub Releases](https://github.com/akiojin/unity-cli/releases). Zum Ausprobieren installieren Sie dieses Tag:

```bash
# macOS / Linux
curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | UNITY_CLI_VERSION=vX.Y.Z-rc.N sh
```

```powershell
# Windows (PowerShell)
$env:UNITY_CLI_VERSION = 'vX.Y.Z-rc.N'; irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex
```

Eine RC-CLI meldet `X.Y.Z-rc.N` als Version und aktualisiert sich nicht selbst. OpenUPM fuhrt nur stabile Versionen, daher deklarieren `setup` und `bridge upgrade` die Bridge statt uber den OpenUPM-Pin per Git URL auf das Tag der CLI (Unity benotigt dafur ein installiertes Git):

```text
https://github.com/akiojin/unity-cli.git?path=UnityCliBridge/Packages/unity-cli-bridge#vX.Y.Z-rc.N
```

`bridge status` meldet dies als `source: git`. Das Bridge-Paket in diesem Tag hat dieselbe Version `X.Y.Z-rc.N`, daher verlangt `versionCheck` weiterhin eine exakte Ubereinstimmung. Um zur stabilen Version zuruckzukehren, fuhren Sie den Installer ohne `UNITY_CLI_VERSION` aus und danach `unity-cli bridge upgrade`; damit wird wieder die OpenUPM-Version gepinnt.

#### Verbindungstest

```bash
unity-cli system ping
unity-cli doctor --output json   # wenn ping fehlschlagt: SAFE_MODE / BRIDGE_NOT_INSTALLED / PORT_IN_USE / ...
```

#### Wartung des verwalteten Binary

```bash
unity-cli cli doctor
unity-cli cli install
```

`unityd` und `lspd` aktualisieren ihre verwalteten `unity-cli` / C# LSP Binaries beim Daemon Start automatisch.
Die verwalteten Kopien liegen unter `UNITY_CLI_TOOLS_ROOT` (oder dem OS Standard Tools Verzeichnis) und werden ohne interaktive Bestatigung aktualisiert.

## Skills (23)

Diese Skills sind Workflow Leitfaden. Die Liste entspricht [docs/skills.md](docs/skills.md) und den Plugin Verzeichnissen unter `.claude-plugin/plugins/unity-cli/skills/`.

| Kategorie | Skills |
| --- | --- |
| Einstieg | `unity-project-bootstrap`, `unity-cli-usage` |
| Szenen und Objekte | `unity-scene-create`, `unity-scene-inspect`, `unity-gameobject-edit`, `unity-prefab-workflow` |
| Assets | `unity-2d-sprite-tilemap`, `unity-asset-management`, `unity-audio-setup`, `unity-addressables` |
| Code | `unity-csharp-navigate`, `unity-csharp-edit`, `unity-csharp-reference` |
| Laufzeit und Tests | `unity-playmode-testing`, `unity-input-system`, `unity-ui-toolkit-build`, `unity-localization`, `unity-ui-automation`, `unity-development-loop`, `unity-vfx-graph` |
| Editor | `unity-editor-tools`, `unity-package-management`, `unity-urp-setup` |

`gh-skills-sync` liegt unter `dev-skills/` und ist ein reiner Entwicklungshelfer. Es gehort nicht zum Plugin.

## Schnelle Beispiele

Importieren Sie lokale `.unitypackage` Dateien oder heruntergeladene Asset Store Pakete ohne Dialog und warten Sie auf Kompilierung und Domain Reload.

```bash
unity-cli package import /absolute/path/Small.unitypackage --output json
unity-cli package cache-list --output json
unity-cli package cache-import "Small Package" --output json
# My Assets offnen, Download manuell drucken, danach automatisch importieren:
unity-cli package asset-store-import 12345 --download-timeout-ms 600000 --output json
```

`--cache-path` oder `UNITY_CLI_ASSET_STORE_CACHE_PATH` setzen einen eigenen Cache.
Auswahl IDs, Timeouts und Wiederherstellung stehen unter [package import commands](README.md#unitypackage-and-asset-store-cache). `package asset-store-open [name-or-id]` und `package asset-store-wait <name-or-id>` fuhren Anzeige und Warten getrennt aus. Download, Login und Besitzprufung bleiben manuell in Unity; die CLI druckt nie Download und liest keine Unity Konto Tokens.

```bash
# Verbindung
unity-cli system ping

# Szene erstellen
unity-cli scene create MainScene

# GameObject uber raw Aufruf erstellen
unity-cli raw create_gameobject --json '{"name":"Player"}'

# C# Code durchsuchen (lokales Tool)
unity-cli tool call search --json '{"pattern":"PlayerController"}'

# Maschinenlesbares Tool Schema ansehen
unity-cli tool schema create_scene --output json

# Andernde Tool Aufrufe als Dry Run (ohne Seiteneffekte)
unity-cli --dry-run tool call create_scene --json '{"sceneName":"PreviewScene"}'

# EditMode Tests ausfuhren
unity-cli tool call run_tests --json '{"mode":"editmode"}'
```

## GWT Spec Workflow

Für [migrierte Bereiche](specs/README.md) gelten die Spezifikationen in `specs/`. Änderungen erfolgen per Pull Request.
Für andere Bereiche gelten weiterhin die Issues mit dem Label `gwt-spec`.

## Beitragen

Externe Beitrage zielen auf den Branch `develop`. Lesen Sie
[CONTRIBUTING.md](CONTRIBUTING.md) vor einem PR, insbesondere Branch Regeln, erforderliche CI und Skill Dokumentation.

## Konfiguration

| Variable | Beschreibung | Standard |
| --- | --- | --- |
| `UNITY_PROJECT_ROOT` | Verzeichnis mit `Assets/` und `Packages/` | auto-detect |
| `UNITY_CLI_HOST` | Unity Editor Host | `localhost` |
| `UNITY_CLI_PORT` | Unity Editor Port | `6400` |
| `UNITY_CLI_AUTH_TOKEN_FILE` | Editor Lockfile JSON mit `authToken` fur Remote oder gemountete Zugangsdaten | *(unset)* |
| `UNITY_CLI_ALLOW_UNAUTHENTICATED` | Temporares Migrations Opt-out. Nur `1` aktiviert es | *(unset)* |
| `UNITY_CLI_TIMEOUT_MS` | Command Timeout (ms) | `30000` |
| `UNITY_CLI_LSP_MODE` | LSP Modus (`off` / `auto` / `required`). `auto` bevorzugt den C# LSP fur die Symbolsuche und fallt auf den lokalen Index zuruck (`backend: "index"`, `fallbackReason`) | `auto` |
| `UNITY_CLI_LSP_AUTO_TIMEOUT_MS` | Obergrenze (ms), wie lange eine `auto` Symbolsuche auf den LSP wartet, bevor sie auf den lokalen Index zuruckfallt | `10000` |
| `UNITY_CLI_TOOLS_ROOT` | Root Verzeichnis fur heruntergeladene Tools | OS default |
| `UNITY_CLI_UNITYD_PORT` | Windows unityd Loopback TCP Port (Client und Daemon) | `6422` |
| `UNITY_CLI_LSPD_PORT` | Windows LSP Daemon Loopback TCP Port (Client und Daemon) | `6421` |
| `UNITY_CLI_NO_AUTO_UPDATE` | Hintergrund Auto Update abschalten (`1` zum Abschalten); hat Vorrang vor der EditorPrefs Einstellung | *(unset)* |

Legacy MCP Umgebungsvariablen werden nicht unterstutzt. Nutzen Sie nur `UNITY_CLI_*`.
Windows Daemon Ports akzeptieren Ganzzahlen von 1 bis 65535; ungesetzt stellen sie die Defaults wieder her. Ubergeben Sie dieselben Werte an Daemon und CLI Clients.
Authentifizierung, Docker und WSL2 stehen im [Konfigurationsleitfaden](docs/configuration.md).

## Dokumentation

- Vollstandiger Command und Tool Katalog: [README.md](README.md#tool-guide) · [specs/README.md](specs/README.md)
- Skill Vertrag und Inventar: [docs/skills.md](docs/skills.md)
- Konfigurationsleitfaden: [docs/configuration.md](docs/configuration.md)
- Architektur: [specs/core/architecture.md](specs/core/architecture.md)
- Entwicklungsgrundsätze: [specs/core/constitution.md](specs/core/constitution.md)
- Hot Reload: [docs/hot-reload.md](docs/hot-reload.md)
- Migrationshinweise: [docs/migration-notes.md](docs/migration-notes.md)
- MCP Dunner Adapter und Client Konfiguration: [docs/mcp.md](docs/mcp.md)
- Vergleich mit dem offiziellen Unity CLI (Funktionen, Latenzmessung, gemeinsame Nutzung): [docs/comparison.md](docs/comparison.md)
- Entwicklungsworkflow und CI: [docs/development.md](docs/development.md)
- Machbarkeit und Grenzen des Asset Store Downloads: [Recherche](docs/asset-store-download-research.md)
- Beitragshandbuch: [CONTRIBUTING.md](CONTRIBUTING.md)
- Release Prozess: [RELEASE.md](RELEASE.md)
- Attribution Vorlagen: [ATTRIBUTION.md](ATTRIBUTION.md)

## Lizenz

MIT. Siehe [ATTRIBUTION.md](ATTRIBUTION.md) fur Attribution Vorlagen bei Redistribution.
