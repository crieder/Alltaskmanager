// Prüft das Entfernen der Kommentare: node --test tools/
import { test } from "node:test";
import assert from "node:assert/strict";
import { stripJs, stripCss, stripHtml, findBanned } from "./ui-build.mjs";

test("JS: Kommentare weg, Strings, Templates und Regex bleiben", () => {
  const src = [
    "// ganze Zeile",
    'const a = "http://x/*y*/"; // hinten',
    "const r = /[&<>\"]/g, u = s.replace(/^[a-z]+:\\/\\//, '');",
    "const t = `a ${b ? `c//d` : \"e\"} /* kein Kommentar */`;",
    "  /* Block",
    "     über Zeilen */",
    "x = y / 2 / z;",
  ].join("\r\n");
  const out = stripJs(src);
  assert.equal(out, [
    'const a = "http://x/*y*/";',
    "const r = /[&<>\"]/g, u = s.replace(/^[a-z]+:\\/\\//, '');",
    "const t = `a ${b ? `c//d` : \"e\"} /* kein Kommentar */`;",
    "x = y / 2 / z;",
  ].join("\r\n"));
});

test("JS: Blockkommentar zwischen Wörtern lässt ein Leerzeichen", () => {
  assert.equal(stripJs("return/*x*/a;"), "return a;");
});

test("CSS und HTML: Kommentare weg", () => {
  assert.equal(stripCss("/* weg */\na { b: \"/*x*/\"; } /* hinten */\n"), "a { b: \"/*x*/\"; }\n");
  assert.equal(stripHtml("<p>\n  <!-- weg -->\n</p>"), "<p>\n</p>");
});

test("Sperrwörter werden gefunden, Impressum ist erlaubt", () => {
  assert.equal(findBanned("f", "Inhaber: Carsten Rieder\nowner: Carsten Rieder").length, 0);
  for (const w of ["CEO", "Owner", "Inhaber", "GUI-Team", "datei_v3.md"]) assert.equal(findBanned("f", w).length, 1, w);
});
