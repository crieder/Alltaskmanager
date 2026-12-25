"""Alltaskmanager: kleine CI-Seite design/ci.html aus Symbol und Farbtokens. Aufruf: python design/make_ci.py"""
import os, re

HERE = os.path.dirname(os.path.abspath(__file__))


def lum(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    c = [x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def cr(a, b):
    x, y = sorted((lum(a), lum(b)))
    return f"{(y + .05) / (x + .05):.1f}".replace(".", ",")


css = open(os.path.join(HERE, "tokens.css"), encoding="utf-8").read()
light = dict(re.findall(r"--([\w-]+):\s*(#[0-9a-f]{6})", css.split("@media")[0]))
dark = {**light, **dict(re.findall(r"--([\w-]+):\s*(#[0-9a-f]{6})", css.split(':root[data-theme="dark"]')[1]))}
icon = open(os.path.join(HERE, "icon", "alltaskmanager.svg"), encoding="utf-8").read()
small = {n: open(os.path.join(HERE, "icon", f"alltaskmanager-{n}px.svg"), encoding="utf-8").read() for n in (16, 20, 24, 32)}
# Unter 40 px die passende Kleinfassung (auf ganze Pixel gezeichnet), sonst der Master
pick = lambda px: icon if px >= 40 else small[min((n for n in small if n >= px), default=32)]
sized = lambda px: pick(px).replace("<svg ", f'<svg width="{px}" height="{px}" ', 1)
pairs = [("ink", "bg", "Text"), ("muted", "bg", "Nebentext"), ("on-primary", "primary", "Hauptaktion"), ("focus", "surface", "Fokusrahmen"),
         ("edge", "surface", "Rand von Feldern"), ("on-head", "head", "Kopfleiste"), ("koralle", "head", "Koralle auf Kopfleiste"),
         ("on-load", "load-low", "Last niedrig"), ("on-load", "load-mid", "Last mittel"), ("on-load", "load-high", "Last hoch")]
rows = "".join(f'<tr><td>{n}</td><td><code>--{a}</code> auf <code>--{b}</code></td><td>{cr(light[a], light[b])} : 1</td><td>{cr(dark[a], dark[b])} : 1</td></tr>' for a, b, n in pairs)
sw = lambda t: "".join(f'<div class="sw"><i style="background:{v}"></i><code>--{k}</code><span>{v}</span></div>' for k, v in t.items())
html = f'''<!doctype html><html lang="de"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Alltaskmanager CI</title>
<style>{css}
body{{margin:0;padding:24px 16px;font:15px/1.6 "Segoe UI",system-ui,sans-serif;background:var(--bg);color:var(--ink)}}main{{max-width:880px;margin:0 auto}}
h1{{font-size:26px;margin:0}}h2{{font-size:18px;margin:32px 0 8px}}p{{max-width:68ch;text-align:justify;text-align-last:left;hyphens:manual}}
.hero{{display:flex;gap:20px;align-items:center;flex-wrap:wrap}}.row{{display:flex;gap:18px;align-items:flex-end;flex-wrap:wrap;padding:16px;border-radius:12px;border:1px solid var(--line);background:var(--surface)}}
.row.dk{{background:#14131d;color:#a8a5b9}}figure{{margin:0;text-align:center;font-size:12px}}figure svg{{display:block}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:6px}}.sw{{display:flex;gap:8px;align-items:center;font-size:13px}}.sw i{{width:28px;height:20px;border-radius:5px;border:1px solid var(--line)}}.sw span{{color:var(--muted)}}
table{{border-collapse:collapse;width:100%;font-size:14px;background:var(--surface)}}th,td{{text-align:left;padding:6px 8px;border-bottom:1px solid var(--line)}}
.app{{border:1px solid var(--line);border-radius:12px;overflow:hidden;background:var(--surface)}}.hd{{display:flex;align-items:center;gap:10px;background:var(--head);color:var(--on-head);padding:10px 14px}}
.ft{{display:flex;justify-content:space-between;align-items:center;padding:10px 14px}}.ft span{{color:var(--muted);font-size:13px}}
button{{font:600 14px "Segoe UI",sans-serif;color:var(--on-primary);background:var(--primary);border:0;border-radius:6px;padding:8px 16px}}button:focus-visible{{outline:2px solid var(--focus);outline-offset:2px}}
ul{{padding-left:20px}}</style>
<main><div class="hero">{sized(96)}<div><h1>Alltaskmanager</h1><div style="color:var(--muted)">Ein Produkt von software.solutions.foryou · CI, Stand 15.11.2026</div></div></div>
<h2>Symbol „Prozessor“</h2>
<p>Ein Prozessor mit einer Pulslinie: Der Alltaskmanager zeigt, was im Rechner gerade arbeitet, Prozesse und Browser-Tabs. Der Prozessor ist dunkelblau mit silbergrauen Kontakten, die Pulslinie korallenrot. Für 16, 20, 24 und 32 px gibt es eigene Fassungen, die auf ganze Pixel gezeichnet sind.</p>
<div class="row">{"".join(f"<figure>{sized(px)}<figcaption>{px}</figcaption></figure>" for px in (128, 64, 48, 32, 24, 16))}</div>
<div class="row dk" style="margin-top:8px">{"".join(f"<figure>{sized(px)}<figcaption>{px}</figcaption></figure>" for px in (64, 48, 32, 24, 16))}</div>
<ul><li>Dateien in <code>design/icon/</code>: SVG (Master ab 40 px und vier Kleinfassungen), PNG in 16, 24, 32, 48, 64, 128, 256 px, <code>alltaskmanager.ico</code> mit allen Größen. Fertig geliefert von Design, nie von Hand ändern.</li>
<li>Nicht erlaubt: umfärben, verzerren, Teile entfernen, Schatten oder Effekte ergänzen.</li>
<li>Schutzraum rundum mindestens 1/8 der Symbolgröße. Kleinste Größe 16 px.</li></ul>
<h2>Farben hell</h2><div class="grid">{sw(light)}</div>
<h2>Farben dunkel</h2><div class="grid">{sw({k: v for k, v in dark.items() if light.get(k) != v})}</div>
<p>Die übrigen Tokens sind im dunklen Thema gleich. Alle Werte stehen in <code>design/tokens.css</code>.</p>
<h2>Rollen</h2>
<ul><li><b>Koralle dunkel</b> (<code>--primary</code>) nur für die eine Hauptaktion je Ansicht, zum Beispiel „Beenden“. Vor dem Beenden fragt der Alltaskmanager nach.</li>
<li><b>Tiefsee</b> (<code>--head</code>) für die Kopfleiste und große Flächen der Marke.</li>
<li><b>Petrol</b> (<code>--focus</code>) für Fokus und Auswahl, Rahmen 2 px mit 2 px Abstand.</li>
<li><b>Koralle, Sand, Cyan</b> nur im Symbol, in kleinen Markierungen und Illustrationen, nie als Textfarbe.</li>
<li><b>Lastskala</b> für CPU, Speicher, Netz: niedrig, mittel, hoch. Die Zahl steht immer daneben, die Stufen unterscheiden sich auch in der Helligkeit (Rot-Grün-Schwäche).</li></ul>
<h2>Kontraste</h2><table><tr><th>Verwendung</th><th>Paar</th><th>hell</th><th>dunkel</th></tr>{rows}</table>
<h2>Beispiel</h2><div class="app"><div class="hd">{sized(22)}<b>Alltaskmanager</b></div><div class="ft"><span>CPU 23 % · RAM 61 %</span><button>Beenden</button></div></div>
<h2>Schrift und Sprache</h2>
<ul><li>Systemschrift Segoe UI, keine Webfonts.</li><li>Du-Ton mit großgeschriebener Anrede, Deutsch und Englisch.</li>
<li>Blocksatz nur für längere Texte, sonst linksbündig. Keine Silbentrennung.</li></ul></main></html>'''
open(os.path.join(HERE, "ci.html"), "w", encoding="utf-8", newline="\n").write(html)
print("ok")
