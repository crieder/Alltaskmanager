# Änderungen

## 1.0.2 (2026-12-27)
- Leistung: Die Kachel „Prozessor“ zeigt den Verlauf der letzten 60 Messwerte, mit Textalternative für Bildschirmleser.
- Sprache: neue Auswahl „Wie System“, voreingestellt; jede andere Systemsprache als Deutsch ergibt Englisch.
- Darstellung: „Wie Windows“ heißt jetzt „Wie System“.
- Die Version steht immer in der Kopfzeile neben dem Namen, bei schmalem Fenster nur die Nummer; Vorabfassungen tragen „Beta n“.
- „Über Alltaskmanager“ mit Datenschutzteil und Knopf „Hinweise“; der Name steht dort nur noch einmal.
- Setup und Deinstallation sprechen Dich auf Deutsch durchgehend mit Du an.
- Einheiten wie „%“ und „MB“ brechen nicht mehr von der Zahl weg.

## 1.0.1 (2026-12-25)
- Neues Logo: Prozessor mit Pulslinie, in Programm, Installer, Kopfleiste und README.
- Eigene Titelleiste mit Minimieren, Maximieren und Schließen; der Name steht nur noch einmal da.
- Die Spalte „Details“ wird als einzige schmaler, kein waagrechter Scrollbalken mehr bei 1180 px.
- Schmale Fenster: Die Kopfleiste bleibt einzeilig, zuerst wird das Suchfeld schmaler.
- Die Oberfläche wird ohne Kommentare ausgeliefert.
- Sehr schmale Fenster (etwa halbseitig angedockt bei 150 oder 200 %): Die Ansichten stehen im Menü „⋯“, Minimieren, Maximieren und Schließen bleiben immer sichtbar.
- Linke Leiste unter 1000 px Fensterbreite eingeklappt, mit Tooltips für Name und Werte.
- Dunkelmodus: auch die Auswahlfelder in den Einstellungen sind dunkel.
- Das Menü „⋯“ lässt sich mit Pfeiltasten, Enter und Escape bedienen.
- Bei offenem Dialog lässt sich das Fenster verschieben, minimieren und schließen.
- Schmale Fußleiste: „Anhalten“ und „Prozess beenden“ stehen zusammen rechts.
- Behoben: Entf wirkte bei offenem Menü auf den markierten Prozess.

## 1.0.0 (2026-12-15)
- Installer (NSIS, pro Benutzer, ohne Administratorrechte) mit Startmenü-Eintrag und Deinstallation; die ZIP bleibt als portable Fassung.
- „Über Alltaskmanager“ mit Version, Kurzanleitung, Impressum und Lizenz.
- Aufgeklappte Browser-Gruppen bleiben offen, auch wenn Prozesstypen dazukommen oder wegfallen.
- Browser-Kindprozesse ohne eigene Gruppenbezeichnung (z. B. Absturzhelfer von Firefox) tragen den Namen ihres Typs.
- Das Fenster startet so groß, dass es samt unterer Leiste in den Arbeitsbereich passt, auch auf kleinen Bildschirmen.
- Das Suchfeld hat einen Namen für Bildschirmleser.
- README, Lizenz (MIT) und Änderungsliste.

## 0.3.1 (2026-12-06)
- Firefox-Tabprozesse zeigen nach „Last messen“ Titel und Domain.
- Tab per Doppelklick oder Kontextmenü „In den Vordergrund“.

## 0.3.0 (2026-12-06)
- Ansicht Tabs: Titel, Domain, Tab nach vorn holen, Lastmessung für Firefox.
- Kürzel E und F für Edge und Firefox, Einzahl bei einem Tab.

## 0.2.2 (2026-11-19)
- Die Reihenfolge friert ein, solange Maus, Menü oder Dialog aktiv sind.
- Elternprozess zählt nur, wenn er älter ist als das Kind.
- Aktionsknopf bleibt auch bei schmalem Fenster sichtbar.

## 0.2.1 (2026-11-16)
- Browser-Prozesse nach Typ gruppiert, Sortierung per Spaltenkopf, Zebrastreifen.
- Gesamtzeile, Prozessbaum zum Aufklappen, Dienste je Prozess, Kontextmenü mit Priorität, größte Verbraucher in der Leiste.

## 0.1.0 (2026-11-15)
- Erste Fassung: Prozessliste, Browser-Gruppierung, Beenden, Deutsch und Englisch.
