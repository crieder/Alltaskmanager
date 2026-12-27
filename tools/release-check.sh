#!/usr/bin/env bash
# Release-Check vor jedem Build/Paket: keine Klartext-E-Mail-Adressen in veröffentlichten Inhalten.
# Aufruf im Repo-Wurzelordner: bash tools/release-check.sh
cd "$(dirname "$0")/.." || exit 1
bad=$(grep -rInE "[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+\.[A-Za-z]{2,}" src src-tauri/src src-tauri/tauri.conf.json src-tauri/Cargo.toml dist/*/LIESMICH.txt docs 2>/dev/null)
if [ -n "$bad" ]; then
  echo "FEHLER: Klartext-E-Mail-Adresse gefunden (nur 'name [at] domain' erlaubt):"; echo "$bad"; exit 1
fi
echo "OK: keine Klartext-E-Mail-Adressen."
# Anrede immer per Du: keine Höflichkeitsform in Oberfläche, Setup, Deinstallation und README
sie=$(grep -rnwE "Sie|Ihr|Ihre|Ihrem|Ihren|Ihrer|Ihres|Ihnen" src/i18n.js src/index.html src-tauri/src src-tauri/nsis README.md CHANGELOG.md 2>/dev/null | grep -v "^src-tauri/nsis/[^:]*:[0-9]*:;")
if [ -n "$sie" ]; then
  echo "FEHLER: Höflichkeitsform gefunden, bitte per Du formulieren:"; echo "$sie"; exit 1
fi
echo "OK: keine Höflichkeitsform."
# Gebaute Oberfläche ohne Kommentare und ohne interne Vermerke (CEO, Owner, Inhaber, GUI-Team, _vN …)
node --test tools/ >/dev/null || { echo "FEHLER: Tests für tools/ui-build.mjs"; exit 1; }
node tools/ui-build.mjs || exit 1
