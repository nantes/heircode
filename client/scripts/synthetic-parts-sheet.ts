/**
 * Visual regression sheet for definitive parts (spec v1 acceptance 6).
 *
 * Renders the fixture units twice — provisional parts vs the delivered bundle —
 * side by side at 192px and 48px on #14161c, as a self-contained HTML file.
 * Review with a human eye BEFORE the parts enter the compositor pipeline;
 * then screenshot with headless Chrome, e.g.:
 *
 *   node_modules/.bin/vite-node scripts/synthetic-parts-sheet.ts -- parts-lote-a.json /tmp/sheet.html
 *   google-chrome --headless --screenshot=/tmp/sheet.png --window-size=1400,1000 /tmp/sheet.html
 *
 * Args: [bundlePath] [outPath]. Without a bundle the sheet shows provisional
 * vs provisional (pipeline smoke check: both columns must be identical).
 */
import { readFileSync, writeFileSync } from "node:fs";
import { composeSyntheticAvatar, type AvatarOp, type SyntheticAvatarInput } from "../src/syntheticAvatar";
import { __setSyntheticPartsEnabled, clearSyntheticParts, registerSyntheticParts, syntheticPartsInfo } from "../src/syntheticParts";

const UNITS: { label: string; input: SyntheticAvatarInput }[] = [
  { label: "tanque Placa chip", input: { id: "sheet-t1", shape: "square", genes: { hp: 175, speed: 8, power: 12, energy: 30 }, chipEquipped: true, stage: "adult" } },
  { label: "rapido Orbe chip", input: { id: "sheet-r1", shape: "circle", genes: { hp: 70, speed: 33, power: 10, energy: 12 }, chipEquipped: true, stage: "adult" } },
  { label: "pegador Filo chip", input: { id: "sheet-p1", shape: "triangle", genes: { hp: 100, speed: 12, power: 31, energy: 36 }, chipEquipped: true, stage: "adult" } },
  { label: "pegador Filo fatiga", input: { id: "sheet-p2", shape: "triangle", genes: { hp: 100, speed: 12, power: 31, energy: 20 }, chipEquipped: true, stage: "adult", fatigue: true } },
  { label: "mutación Aristas", input: { id: "sheet-m1", shape: "triangle", genes: { hp: 120, speed: 10, power: 28, energy: 30 }, chipEquipped: true, stage: "adult", mutation: "AristasDeDiamante" } },
  { label: "mutación Superconductor", input: { id: "sheet-m2", shape: "square", genes: { hp: 120, speed: 10, power: 20, energy: 38 }, chipEquipped: true, stage: "adult", mutation: "Superconductor" } },
  { label: "sin chip", input: { id: "sheet-n1", shape: "circle", genes: { hp: 100, speed: 10, power: 20, energy: 30 }, chipEquipped: false, stage: "adult" } },
  { label: "daño 3", input: { id: "sheet-d1", shape: "square", genes: { hp: 150, speed: 14, power: 22, energy: 25 }, chipEquipped: true, stage: "adult", damage: 3 } },
  { label: "infante", input: { id: "sheet-i1", shape: "triangle", genes: { hp: 100, speed: 10, power: 20, energy: 30 }, chipEquipped: false, stage: "infant" } },
];

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");

function opToSvg(op: AvatarOp): string {
  const a = op.alpha !== undefined && op.alpha !== 1 ? ` opacity="${op.alpha}"` : "";
  switch (op.kind) {
    case "ellipse":
      return `<ellipse cx="${op.cx}" cy="${op.cy}" rx="${op.rx}" ry="${op.ry}" fill="${op.fill}"${a}/>`;
    case "circle":
      return `<circle cx="${op.cx}" cy="${op.cy}" r="${op.r}"${op.fill ? ` fill="${op.fill}"` : ' fill="none"'}${op.stroke ? ` stroke="${op.stroke}" stroke-width="${op.lw ?? 1}"` : ""}${a}/>`;
    case "rect":
      return `<rect x="${op.x}" y="${op.y}" width="${op.w}" height="${op.h}"${op.rx ? ` rx="${op.rx}"` : ""}${op.fill ? ` fill="${op.fill}"` : ' fill="none"'}${op.stroke ? ` stroke="${op.stroke}" stroke-width="${op.lw ?? 1}"` : ""}${a}/>`;
    case "path":
      return `<path d="${esc(op.d)}"${op.fill ? ` fill="${op.fill}"` : ' fill="none"'}${op.stroke ? ` stroke="${op.stroke}" stroke-width="${op.lw ?? 1}"` : ""} stroke-linejoin="round" stroke-linecap="round"${a}/>`;
    case "line":
      return `<polyline points="${op.pts.map((p) => p.join(",")).join(" ")}" fill="none" stroke="${op.stroke}" stroke-width="${op.lw}" stroke-linecap="round"${a}/>`;
    case "group": {
      const t: string[] = [];
      if (op.cx !== undefined && op.cy !== undefined) t.push(`translate(${op.cx} ${op.cy})`);
      if (op.scaleX !== undefined || op.scaleY !== undefined) t.push(`scale(${op.scaleX ?? 1} ${op.scaleY ?? 1})`);
      if (op.rotateDeg) t.push(`rotate(${op.rotateDeg})`);
      if (op.cx !== undefined && op.cy !== undefined) t.push(`translate(${-op.cx} ${-op.cy})`);
      return `<g transform="${t.join(" ")}">${op.ops.map(opToSvg).join("")}</g>`;
    }
  }
}

function cell(input: SyntheticAvatarInput, size: number): string {
  const ops = composeSyntheticAvatar(input);
  return `<svg width="${size}" height="${size}" viewBox="0 0 96 96">${ops.map(opToSvg).join("")}</svg>`;
}

const bundlePath = process.argv[2]?.endsWith(".json") ? process.argv[2] : undefined;
const outPath = (bundlePath ? process.argv[3] : process.argv[2]) ?? "/tmp/synthetic-parts-sheet.html";

let registered = 0;
let bundleVersion = "(none — pipeline smoke check: both columns must be identical)";
if (bundlePath) {
  const bundle = JSON.parse(readFileSync(bundlePath, "utf-8"));
  const r = registerSyntheticParts(bundle);
  if (!r.ok) {
    console.error("BUNDLE REJECTED:");
    for (const e of r.errors) console.error(" -", e);
    process.exit(1);
  }
  registered = r.registered;
  bundleVersion = syntheticPartsInfo().version;
}

__setSyntheticPartsEnabled(false);
const provisional = new Map(UNITS.map((u) => [u.label, u.input]));
__setSyntheticPartsEnabled(true);
const definitive = new Map(UNITS.map((u) => [u.label, u.input]));

const rows = UNITS.map((u) => {
  __setSyntheticPartsEnabled(false);
  const p192 = cell(provisional.get(u.label)!, 192);
  const p48 = cell(provisional.get(u.label)!, 48);
  __setSyntheticPartsEnabled(true);
  const d192 = cell(definitive.get(u.label)!, 192);
  const d48 = cell(definitive.get(u.label)!, 48);
  __setSyntheticPartsEnabled(null);
  const same = p192 === d192;
  return `<tr><td class="lbl">${esc(u.label)}${same ? ' <span class="same">= provisional</span>' : ' <span class="diff">← changed</span>'}</td><td>${p192}</td><td>${p48}</td><td>${d192}</td><td>${d48}</td></tr>`;
}).join("");

const html = `<!doctype html><html><head><meta charset="utf-8"><style>
body { background: #14161c; color: #c9d4e3; font: 13px/1.4 system-ui, sans-serif; margin: 24px; }
table { border-collapse: collapse; }
td { padding: 8px 14px; vertical-align: middle; }
td svg { display: block; background: #14161c; outline: 1px solid #262c38; }
.lbl { color: #8fa1b9; min-width: 170px; }
.same { color: #5b6b80; }
.diff { color: #f5a524; }
h1 { font-size: 16px; } h1 span { color: #8fa1b9; font-weight: normal; }
</style></head><body>
<h1>Synthetic parts regression sheet <span>— bundle: ${esc(bundleVersion)} (${registered} parts) · ${new Date().toISOString()}</span></h1>
<table><tr><th></th><th>provisional 192</th><th>48</th><th>bundle 192</th><th>48</th></tr>${rows}</table>
</body></html>`;

writeFileSync(outPath, html);
console.log(`sheet written: ${outPath} (bundle ${bundleVersion}, ${registered} parts)`);
