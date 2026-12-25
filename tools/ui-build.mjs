// Baut die ausgelieferte Oberfläche: kopiert src/ nach build/ui/ ohne Kommentare
// und bricht ab, wenn in den gebauten Dateien noch interne Vermerke stehen.
// Aufruf: node tools/ui-build.mjs (läuft automatisch über src-tauri/build.rs)
import { readdirSync, readFileSync, writeFileSync, mkdirSync, rmSync } from "node:fs";
import { join, dirname, extname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const SRC = join(root, "src");
const OUT = join(root, "build", "ui");

// Wörter, die in keiner ausgelieferten Datei stehen dürfen. „Inhaber“ und „owner“ nur im Impressum.
const BANNED = [/CEO/, /Owner(?!: Carsten Rieder)/i, /Inhaber(?!: Carsten Rieder)/, /GUI-Team/, /Design-Team/, /_v[0-9]/,
  /freigegeben/i, /Freigabe/, /docs\//];

// Nach diesen Zeichen beginnt mit „/“ ein regulärer Ausdruck, sonst ist es eine Division.
const REGEX_BEFORE = new Set(["(", ",", "=", ":", "[", "!", "&", "|", "?", ";", "{", "}", "+", "-", "*", "%", "<", ">", "~", "^", ""]);

// Entfernt einen Kommentar; stand er allein in der Zeile, verschwindet die ganze Zeile.
function cut(out, s, i) {
  const ls = out.lastIndexOf("\n") + 1;
  const nl = s[i] === "\n" ? 1 : s[i] === "\r" && s[i + 1] === "\n" ? 2 : 0;
  if (/^[ \t]*$/.test(out.slice(ls)) && (nl || i >= s.length)) return { out: out.slice(0, ls), i: i + nl };
  const o = out.replace(/[ \t]+$/, "");
  // mitten in der Zeile: Wortzeichen links und rechts nicht zusammenkleben (return/*x*/a)
  return { out: /[\w$]$/.test(o) && /^[\w$]/.test(s.slice(i)) ? o + " " : o, i };
}

export function stripJs(s) {
  let out = "", i = 0, prev = "";
  const tpl = []; // Klammertiefe je offenem ${ … } in Template-Strings
  let depth = 0;
  const str = (q) => { // String bis zum schließenden q kopieren
    let j = i + 1;
    while (j < s.length && s[j] !== q) { if (s[j] === "\\") j++; j++; }
    out += s.slice(i, j + 1); i = j + 1; prev = q;
  };
  const template = () => { // ab i (nach ` oder }) bis ` oder ${
    let j = i;
    while (j < s.length) {
      if (s[j] === "\\") { j += 2; continue; }
      if (s[j] === "`") { out += s.slice(i, j + 1); i = j + 1; prev = "`"; return; }
      if (s[j] === "$" && s[j + 1] === "{") { out += s.slice(i, j + 2); i = j + 2; tpl.push(depth); depth = 0; prev = "{"; return; }
      j++;
    }
    throw new Error("Template-String ohne Ende");
  };
  while (i < s.length) {
    const c = s[i], n = s[i + 1];
    if (c === "/" && n === "/") {
      while (i < s.length && s[i] !== "\n" && s[i] !== "\r") i++;
      ({ out, i } = cut(out, s, i));
    } else if (c === "/" && n === "*") {
      const e = s.indexOf("*/", i + 2);
      if (e < 0) throw new Error("Blockkommentar ohne Ende");
      i = e + 2;
      ({ out, i } = cut(out, s, i));
    } else if (c === "'" || c === '"') {
      str(c);
    } else if (c === "`") {
      out += c; i++; template();
    } else if (c === "/" && (REGEX_BEFORE.has(prev) || /(^|[^\w$])(return|typeof|case|in|of|void|delete|throw|new)$/.test(out.trimEnd()))) {
      let j = i + 1, cls = false;
      while (j < s.length && (cls || s[j] !== "/")) {
        if (s[j] === "\\") j++; else if (s[j] === "[") cls = true; else if (s[j] === "]") cls = false;
        j++;
      }
      j++;
      while (/[a-z]/i.test(s[j] || "")) j++;
      out += s.slice(i, j); i = j; prev = "a";
    } else {
      if (c === "{") depth++;
      if (c === "}") {
        if (depth === 0 && tpl.length) { out += c; i++; depth = tpl.pop(); template(); continue; }
        depth--;
      }
      out += c; i++;
      if (!/\s/.test(c)) prev = /[\w$)\].]/.test(c) ? "a" : c;
    }
  }
  return out;
}

export function stripCss(s) {
  let out = "", i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === "/" && s[i + 1] === "*") {
      const e = s.indexOf("*/", i + 2);
      if (e < 0) throw new Error("Blockkommentar ohne Ende");
      i = e + 2;
      ({ out, i } = cut(out, s, i));
    } else if (c === "'" || c === '"') {
      let j = i + 1;
      while (j < s.length && s[j] !== c) { if (s[j] === "\\") j++; j++; }
      out += s.slice(i, j + 1); i = j + 1;
    } else { out += c; i++; }
  }
  return out;
}

export const stripHtml = (s) => s.replace(/[ \t]*<!--[\s\S]*?-->[ \t]*\n?/g, "");

export function findBanned(name, text) {
  const hits = [];
  text.split("\n").forEach((line, k) => {
    for (const re of BANNED) if (re.test(line)) hits.push(`${name}:${k + 1}: ${re} → ${line.trim().slice(0, 100)}`);
  });
  return hits;
}

const STRIP = { ".js": stripJs, ".mjs": stripJs, ".css": stripCss, ".html": stripHtml };

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  rmSync(OUT, { recursive: true, force: true });
  mkdirSync(OUT, { recursive: true });
  const hits = [];
  for (const f of readdirSync(SRC)) {
    const raw = readFileSync(join(SRC, f));
    const fn = STRIP[extname(f).toLowerCase()];
    const data = fn ? fn(raw.toString("utf8")) : raw;
    writeFileSync(join(OUT, f), data);
    if (fn) hits.push(...findBanned(f, data));
  }
  if (hits.length) {
    console.error("FEHLER: interne Vermerke in der gebauten Oberfläche:\n" + hits.join("\n"));
    process.exit(1);
  }
  console.log(`OK: Oberfläche ohne Kommentare nach build/ui/ (${readdirSync(OUT).length} Dateien).`);
}
