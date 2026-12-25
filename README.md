<img src="design/icon/alltaskmanager-128.png" width="128" height="128" alt="Alltaskmanager-Logo">

# Alltaskmanager

Der Alltaskmanager zeigt alle laufenden Prozesse unter Windows. Browser-Prozesse von Chrome, Edge und Firefox sind nach Typ gruppiert, die offenen Tabs stehen in einer eigenen Liste. So siehst Du, welcher Browser und welcher Tab gerade Rechenzeit und Arbeitsspeicher braucht.

## Funktionen

- **Prozesse:** alle Programme mit CPU, Arbeitsspeicher, Datenträger und Netzwerk. Die Ansicht ist ein Prozessbaum zum Aufklappen. Browser sind nach Prozesstyp gruppiert (Tabs, Erweiterungen, Grafik, Netzwerkdienst, Hilfsprozesse).
- **Browser:** Summen je Browser, dazu WebView2-Prozesse mit der App, zu der sie gehören.
- **Tabs:** offene Tabs mit Titel und Domain. Ein Doppelklick holt den Tab nach vorn. „Last messen“ zeigt CPU und Arbeitsspeicher je Firefox-Tab.
- **Leistung:** Auslastung des Rechners und die größten Verbraucher.
- **Kontextmenü:** in den Vordergrund holen, Priorität setzen, Prozess oder Prozessbaum beenden. Wichtige Windows-Prozesse sind gegen versehentliches Beenden geschützt.
- **Sprachen:** Deutsch und Englisch.

Der Alltaskmanager sendet keine Daten, alles bleibt auf dem Rechner. Er läuft nur, solange sein Fenster offen ist, und richtet weder Autostart noch Hintergrunddienst ein.

## Systemanforderungen

- Windows 10 oder 11, 64 Bit
- Microsoft Edge WebView2 Runtime. Unter Windows 11 ist sie vorhanden, sonst lädt der Installer sie nach.

## Installation

**Installer:** `Alltaskmanager_<Version>_x64-setup.exe` starten. Er installiert für den angemeldeten Benutzer, braucht keine Administratorrechte und legt einen Eintrag im Startmenü an.

**Portabel:** die ZIP-Datei entpacken und `alltaskmanager.exe` starten. Dabei wird nichts installiert.

Prozesse anderer Benutzer kann der Alltaskmanager nur anzeigen. Zum Beenden über das Menü „Als Administrator neu starten“ wählen.

## Update

Den Installer der neuen Version starten. Er ersetzt die alte Version, die Einstellungen bleiben erhalten. Eine automatische Update-Suche gibt es nicht.

## Deinstallation

Unter **Einstellungen → Apps → Installierte Apps** „Alltaskmanager“ deinstallieren. Wenn Du dabei das Feld zum Löschen der App-Daten ankreuzt, entfernt die Deinstallation auch die Einstellungen. Die portable Fassung löscht man einfach mit ihrem Ordner. Ihre Einstellungen liegen unter `%LOCALAPPDATA%\at.foryou.solutions.alltaskmanager`.

## Entwicklung

Rust (stable) und Tauri 2, die Oberfläche ist reines HTML, CSS und JavaScript ohne Build-Schritt.

```
cd src-tauri
cargo test
cargo tauri build
```

## Lizenz

MIT, siehe [LICENSE](LICENSE).
