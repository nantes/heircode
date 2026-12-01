// Local page for rating display + ranked queue: pair found -> ready with the saved lineup -> encounter created by the server.
// Local/isolated only. The match screen itself (turns, frozen notice) is not part of this page.
import { syntheticPartsEnabled } from "./syntheticParts";
type Season = { matches: number; min_matches: number; ends_at_utc: number; eligible: number; min_eligible: number; projected_band: string | null; last_season: { band_before: string; band_after: string; matches: number } | null };
type Rating = { state: "ok"; rating: number; band: string; provisional_note: string | null; days_absent: number; grace_days_left: number; decayed_points: number; season?: Season } | { state: "unavailable"; reason: string };
type Queue = { state: "not_queued" } | { state: "waiting"; waited_secs: number; window: number } | { state: "no_rival_now" } | { state: "disconnected" } | { state: "rival_left" } | { state: "pair_found"; rival_rating: number; you_ready: boolean; rival_ready: boolean } | { state: "match_started"; match_id: string } | { state: "start_failed" } | { state: "unavailable"; reason: string };
const root = document.getElementById("rq-root")!;
const css = `
[hidden]{display:none !important;}
body { margin:0; background:#12151c; color:#e8ebf2; font:15px/1.45 -apple-system,"Segoe UI",Roboto,system-ui,sans-serif; }
#rq-root { max-width:520px; margin:auto; padding:32px 16px; }
.rq-head { display:flex; justify-content:space-between; align-items:baseline; margin-bottom:18px; }
.rq-head h1 { font-size:20px; letter-spacing:.5px; margin:0; }
.rq-head span { color:#9aa3b5; font-size:11px; }
.card { background:#1c2230; border-radius:14px; padding:20px; margin-bottom:16px; }
.rq-top { display:flex; justify-content:space-between; align-items:center; gap:16px; }
.rq-num { font-size:44px; font-weight:800; line-height:1; }
.rq-lbl { color:#9aa3b5; font-size:11px; text-transform:uppercase; letter-spacing:1.2px; margin-bottom:6px; }
.rq-band { text-align:center; }
.rq-badge { width:64px; height:64px; border-radius:16px; display:flex; align-items:center; justify-content:center; font-size:32px; font-weight:800; margin:0 auto; }
.rq-badge.band-B { background:linear-gradient(160deg,#3b4a6b,#26324d); border:2px solid #7aa2f7; color:#7aa2f7; }
.rq-badge.band-A { background:linear-gradient(160deg,#5a4a1e,#3d3113); border:2px solid #e8c25a; color:#e8c25a; }
.chip { display:inline-flex; align-items:center; gap:5px; background:#232b3d; color:#9aa3b5; border:0; border-radius:999px; padding:4px 10px; font-size:12px; margin-top:10px; position:relative; cursor:help; font-family:inherit; }
.chip b { color:#e8ebf2; font-weight:600; }
.chip .tip { display:none; position:absolute; top:135%; left:0; width:min(250px,78vw); background:#0d1017; border:1px solid #2b3448; border-radius:10px; padding:10px 12px; color:#e8ebf2; font-size:12.5px; text-align:left; z-index:5; box-shadow:0 8px 24px rgba(0,0,0,.5); cursor:default; }
.chip.open .tip { display:block; }
hr.rq-sep { border:0; border-top:1px solid #2b3448; margin:18px 0; }
.rq-season-row { display:flex; justify-content:space-between; align-items:baseline; gap:8px; }
.rq-close { color:#9aa3b5; font-size:12px; white-space:nowrap; }
.rq-segs { display:flex; gap:4px; margin:10px 0 8px; }
.rq-segs i { flex:1; height:10px; border-radius:3px; background:#2b3448; }
.rq-segs i.on { background:#e8c25a; }
.rq-sub { color:#9aa3b5; font-size:12.5px; }
details.rq-more { margin:2px 0 18px; }
details.rq-more summary { text-align:center; color:#9aa3b5; font-size:13px; cursor:pointer; list-style:none; }
details.rq-more summary::after { content:" ▾"; }
details.rq-more[open] summary::after { content:" ▴"; }
details.rq-more .body { background:#1c2230; border-radius:12px; padding:14px 16px; margin-top:10px; color:#b8c0cc; font-size:13.5px; display:grid; gap:8px; }
.lb-row { display:flex; align-items:baseline; gap:10px; padding:6px 8px; border-radius:8px; }
.lb-row.you { background:#232b3d; }
.lb-pos { color:#9aa3b5; width:26px; text-align:right; font-variant-numeric:tabular-nums; }
.lb-name { flex:1; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.lb-band { font-weight:700; }
.lb-band.band-A { color:#e8c25a; }
.lb-band.band-B { color:#7aa2f7; }
.lb-num { font-variant-numeric:tabular-nums; color:#e8ebf2; min-width:40px; text-align:right; }
.lb-dec { color:#e8836b; font-size:12px; }
.lb-empty { color:#9aa3b5; }
#rq-queue { text-align:center; color:#9aa3b5; font-size:13px; min-height:20px; margin:0 0 12px; }
#rq-next { text-align:center; color:#e8c25a; font-size:13px; margin:0 0 12px; }
button.rq-go { display:block; width:100%; background:#e8c25a; color:#221a05; border:0; border-radius:12px; padding:16px; font-size:17px; font-weight:700; cursor:pointer; font-family:inherit; }
button.rq-go:disabled { opacity:.45; cursor:default; }
button.rq-cancel { display:block; width:100%; background:transparent; color:#e8ebf2; border:1px solid #4a5568; border-radius:12px; padding:12px; font:14px inherit; cursor:pointer; margin-top:10px; }
a.rq-roster { display:block; text-align:center; color:#9db4e8; font-size:13.5px; margin-top:14px; text-decoration:none; }
button.rq-logout { display:block; margin:26px auto 0; padding:6px 0; background:none; border:0; color:#9aa3b5; font:12px inherit; text-decoration:underline; cursor:pointer; }
a.rq-openlink { display:none; width:100%; text-align:center; background:#e8c25a; color:#221a05; border-radius:12px; padding:16px; font-weight:700; text-decoration:none; margin-top:10px; box-sizing:border-box; }
@media (max-width:480px){ .rq-num{font-size:38px} .rq-badge{width:56px;height:56px;font-size:28px} }
`;
const styleEl = document.createElement("style"); styleEl.textContent = css; document.head.appendChild(styleEl);
const h = (tag: string, id?: string): any => { const e = document.createElement(tag); if (id) e.id = id; return e; };
const head = h("header"); head.className = "rq-head";
const title = h("h1"); title.textContent = "Meow · ranking";
const note = h("span"); note.textContent = "versión de prueba";
head.append(title, note);
const ratingBox = h("section", "rq-rating"); ratingBox.className = "card";
const more = h("details", "rq-more"); more.className = "rq-more"; more.hidden = true;
const moreSum = h("summary"); moreSum.textContent = "¿Cómo funcionan el rating y las bandas?";
const moreBody = h("div"); moreBody.className = "body";
more.append(moreSum, moreBody);
const ranking = h("details", "rq-lb"); ranking.className = "rq-more"; ranking.hidden = !syntheticPartsEnabled();
const rankingSum = h("summary"); rankingSum.textContent = "Ranking general (experimental)";
const rankingBody = h("div"); rankingBody.className = "body";
ranking.append(rankingSum, rankingBody);
type RankingEntry = { position: number; player: string; band: string; provisional: boolean; you: boolean; rating?: number; decayed_points?: number; days_absent?: number };
type Ranking = { state: "ok"; show: { number: boolean; decay: boolean }; entries: RankingEntry[] } | { state: "unavailable"; reason: string };
async function loadRanking() {
  rankingBody.dataset.loaded = "1";
  rankingBody.textContent = "Cargando…";
  let r: Ranking;
  try { r = await call("GET", "/ranking/general"); } catch { rankingBody.textContent = "No se pudo cargar el ranking."; return; }
  rankingBody.textContent = "";
  if (r.state !== "ok") { const p = h("div"); p.className = "lb-empty"; p.textContent = "Ranking no disponible por ahora."; rankingBody.append(p); return; }
  if (r.entries.length === 0) { const p = h("div"); p.className = "lb-empty"; p.textContent = "Todavía no hay jugadores con rating."; rankingBody.append(p); return; }
  for (const e of r.entries) {
    const row = h("div"); row.className = "lb-row" + (e.you ? " you" : "");
    const pos = h("span"); pos.className = "lb-pos"; pos.textContent = String(e.position);
    const name = h("span"); name.className = "lb-name"; name.textContent = e.player + (e.you ? " (vos)" : "") + (e.provisional ? " ⚡" : "");
    const band = h("span"); band.className = `lb-band band-${e.band === "A" ? "A" : "B"}`; band.textContent = e.band;
    row.append(pos, name, band);
    if (e.rating !== undefined) { const num = h("span"); num.className = "lb-num"; num.textContent = String(e.rating); row.append(num); }
    if (e.decayed_points !== undefined && e.decayed_points > 0) { const dec = h("span"); dec.className = "lb-dec"; dec.textContent = `📉 −${e.decayed_points}`; row.append(dec); }
    rankingBody.append(row);
  }
}
ranking.addEventListener("toggle", () => { if (ranking.open && !rankingBody.dataset.loaded) void loadRanking(); });
const next = h("div", "rq-next"); next.hidden = true;
const queueBox = h("section", "rq-queue"); queueBox.setAttribute("role", "status");
const join = h("button", "rq-join"); join.className = "rq-go"; join.textContent = "Buscar rival";
const leave = h("button", "rq-leave"); leave.className = "rq-cancel"; leave.textContent = "Cancelar búsqueda"; leave.hidden = true;
const ready = h("button", "rq-ready"); ready.className = "rq-go"; ready.textContent = "Listo con mi alineación guardada"; ready.hidden = true; ready.style.marginTop = "10px";
const open = h("a", "rq-open"); open.className = "rq-openlink"; open.textContent = "Abrir la partida"; open.href = "/?hosted=1";
const roster = h("a", "rq-roster"); roster.className = "rq-roster"; roster.textContent = "Mi plantel (criar, entrenar, equipar, alineación)"; roster.href = "/?hosted=1&roster=1";
const logout = h("button", "rq-logout"); logout.className = "rq-logout"; logout.textContent = "Cerrar sesión";
logout.onclick = async () => {
  logout.disabled = true; logout.textContent = "Cerrando…";
  let confirmed = false;
  try { const r = await fetch("/session/logout", { method: "POST", credentials: "same-origin", cache: "no-store" }); confirmed = r.status === 204 || r.status === 401; } catch { confirmed = false; }
  if (!confirmed) { logout.disabled = false; logout.textContent = "Cerrar sesión"; const m = h("p", "rq-logout-error"); m.setAttribute("role", "alert"); m.textContent = "No se pudo confirmar el cierre de sesión. Probá de nuevo."; logout.after(m); return; }
  const done = h("p", "rq-logged-out"); done.setAttribute("role", "status"); done.textContent = "Sesión cerrada en este dispositivo. Para volver a entrar necesitás una invitación o tu contraseña.";
  root.replaceChildren(done);
};
root.append(head, ratingBox, more, ranking, next, queueBox, join, leave, ready, open, roster, logout);
const json = { "Content-Type": "application/json" };
async function call(method: string, path: string) { const r = await fetch(path, { method, headers: method === "GET" ? {} : json, credentials: "same-origin" }); if (r.status === 401) throw new Error("session"); return r.json(); }
// Tooltip chips: tap/click toggles, one open at a time, click elsewhere closes.
let openChip: any = null;
function closeChip() { if (openChip) { openChip.classList.remove("open"); openChip.setAttribute("aria-expanded", "false"); openChip = null; } }
document.addEventListener("click", closeChip);
function chip(id: string, labelHtml: string, tipText: string) {
  const c = h("button", id); c.type = "button"; c.className = "chip"; c.setAttribute("aria-expanded", "false");
  const lab = h("span"); lab.innerHTML = labelHtml;
  const tip = h("span"); tip.className = "tip"; tip.setAttribute("role", "tooltip"); tip.textContent = tipText;
  c.append(lab, tip);
  c.onclick = (ev: any) => { ev.stopPropagation(); const was = c.classList.contains("open"); closeChip(); if (!was) { c.classList.add("open"); c.setAttribute("aria-expanded", "true"); openChip = c; } };
  return c;
}
const MESES = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
function showRating(r: Rating) {
  moreBody.textContent = "";
  if (r.state !== "ok") { ratingBox.textContent = "Rating no disponible por ahora."; more.hidden = true; return; }
  more.hidden = false;
  ratingBox.textContent = "";
  const top = h("div"); top.className = "rq-top";
  const left = h("div");
  const l1 = h("div"); l1.className = "rq-lbl"; l1.textContent = "Rating";
  const num = h("div", "rq-rating-head"); num.className = "rq-num"; num.textContent = String(r.rating);
  left.append(l1, num);
  if (r.provisional_note) left.append(chip("rq-rating-prov", "⚡ <b>Provisional</b> ⓘ", r.provisional_note + (r.band === "B" ? " Los jugadores nuevos empiezan en la banda B." : "")));
  const right = h("div"); right.className = "rq-band";
  const l2 = h("div"); l2.className = "rq-lbl"; l2.textContent = "Banda";
  const badge = h("div"); badge.className = `rq-badge band-${r.band === "A" ? "A" : "B"}`; badge.textContent = r.band;
  right.append(l2, badge);
  top.append(left, right);
  ratingBox.append(top);
  const se = r.season;
  if (se) {
    const sep = h("hr"); sep.className = "rq-sep"; ratingBox.append(sep);
    const season = h("div");
    const row = h("div"); row.className = "rq-season-row";
    const l3 = h("div"); l3.className = "rq-lbl"; l3.textContent = "Temporada";
    const d = new Date(se.ends_at_utc * 1000);
    const close = h("div"); close.className = "rq-close"; close.textContent = `cierra el ${d.getUTCDate()} ${MESES[d.getUTCMonth()]} ${d.getUTCFullYear()} · UTC`;
    row.append(l3, close);
    const segs = h("div"); segs.className = "rq-segs";
    const total = Math.max(1, se.min_matches);
    for (let i = 0; i < total; i++) { const seg = document.createElement("i"); if (i < Math.min(se.matches, total)) seg.className = "on"; segs.appendChild(seg); }
    const need = Math.max(0, se.min_matches - se.matches);
    const proj = need > 0 ? `te faltan ${need} para poder cambiar de banda` : se.projected_band ? `si cerrara hoy, quedarías en banda ${se.projected_band}` : `aún no hay clasificados suficientes (${se.eligible}/${se.min_eligible}) para cambiar bandas`;
    const sub = h("div", "season-current"); sub.className = "rq-sub"; sub.textContent = `${se.matches}/${se.min_matches} partidas · ${proj}.`;
    season.append(row, segs, sub);
    if (r.decayed_points > 0) season.append(chip("rq-rating-decay", `📉 <b>−${r.decayed_points} puntos</b> ⓘ`, `Estuviste ${r.days_absent} días sin jugar. La banda solo cambia al cierre de temporada.`));
    else if (r.grace_days_left > 0) season.append(chip("rq-rating-grace", `🛡 <b>${r.grace_days_left} días de gracia</b> ⓘ`, "No perdés puntos por inactividad durante este período. La banda solo cambia al cierre de temporada."));
    ratingBox.append(season);
  }
  // Full texts live in the collapsible: nothing informational is removed, only relocated.
  const add = (text: string) => { const d = document.createElement("div"); d.textContent = text; moreBody.appendChild(d); };
  if (r.provisional_note) add(r.provisional_note + (r.band === "B" ? " Los jugadores nuevos empiezan en la banda B." : ""));
  const decay = r.decayed_points > 0 ? `Perdiste ${r.decayed_points} puntos por ${r.days_absent} días sin jugar.` : r.grace_days_left > 0 ? `Te quedan ${r.grace_days_left} días de gracia sin perder puntos.` : "";
  if (decay) add(decay);
  add("La banda solo cambia al cierre de temporada.");
  if (se) {
    const need = Math.max(0, se.min_matches - se.matches);
    const proj = need > 0 ? `te faltan ${need} partidas para poder cambiar de banda.` : se.projected_band ? `si cerrara hoy, quedarías en banda ${se.projected_band}.` : `aún no hay jugadores clasificados suficientes (${se.eligible}/${se.min_eligible}) para cambiar bandas.`;
    add(`Temporada actual: ${se.matches}/${se.min_matches} partidas, cierra el ${new Date(se.ends_at_utc * 1000).toISOString().slice(0, 10)} (UTC); ${proj}`);
    const ls = se.last_season;
    if (ls) add(`Temporada anterior: ${ls.band_before === "B" && ls.band_after === "A" ? "subiste a la banda A" : ls.band_before === "A" && ls.band_after === "B" ? "bajaste a la banda B" : `seguiste en la banda ${ls.band_after}`} (${ls.matches} partidas jugadas).`);
  }
  add("Cuando los dos estén listos, el servidor crea el encuentro.");
}
let noLineup = false; let lastQ: Queue = { state: "not_queued" };
function applyJoin() { if (noLineup && lastQ.state === "not_queued") join.disabled = true; }
function showQueue(q: Queue, fromPoll = false) {
  lastQ = q;
  // The server reports no_rival_now / disconnected once; keep that message until the player acts again.
  if (fromPoll && q.state === "not_queued" && (queueBox.dataset.state === "no_rival_now" || queueBox.dataset.state === "disconnected" || queueBox.dataset.state === "lost_place")) return;
  // A poll that finds nobody queued after we were searching or paired means the server no longer holds our place
  // (for example after a restart). The cause is not known to the client, so the text does not claim one.
  const wasQueued = ["waiting", "pair_found", "rival_left"].includes(queueBox.dataset.state ?? "");
  const lostPlace = fromPoll && q.state === "not_queued" && wasQueued;
  const text: Record<string, string> = {
    not_queued: lostPlace ? "Ya no estás en la cola: el servidor no conserva tu lugar. Volvé a buscar." : "No estás en la cola.",
    waiting: q.state === "waiting" ? `Buscando rival de rating parecido… ${q.waited_secs} s (margen ±${Math.round(q.window)}).` : "",
    no_rival_now: "No hay rival de rating parecido ahora. Podés volver a buscar más tarde.",
    rival_left: "Tu rival salió. Seguís en la cola y buscamos otro.",
    disconnected: "Se perdió la conexión mientras buscabas y saliste de la cola. Volvé a buscar.",
    pair_found: q.state === "pair_found" ? `Rival encontrado (rating ${q.rival_rating}). ${q.you_ready ? (q.rival_ready ? "Creando el encuentro…" : "Estás listo. Esperando a tu rival.") : (q.rival_ready ? "Tu rival ya está listo." : "Confirmá tu alineación guardada para empezar.")}` : "",
    match_started: q.state === "match_started" ? `Encuentro ranked creado (${q.match_id}).` : "",
    start_failed: "No se pudo crear el encuentro. Podés volver a confirmar.",
    unavailable: "Cola no disponible por ahora.",
  };
  queueBox.textContent = text[q.state] ?? "";
  queueBox.dataset.state = lostPlace ? "lost_place" : q.state;
  const active = q.state === "waiting" || q.state === "pair_found" || q.state === "rival_left" || q.state === "match_started";
  join.disabled = active; leave.hidden = !active; leave.disabled = !active;
  open.hidden = q.state !== "match_started"; open.style.display = q.state === "match_started" ? "block" : "none";
  ready.hidden = q.state !== "pair_found"; ready.disabled = q.state === "pair_found" && q.you_ready;
  applyJoin();
}
// First-run guidance: ranked needs a saved lineup. Read-only; the roster page does the actual preparation.
async function showNext() {
  try {
    const roster = await call("GET", "/me/roster");
    const lineup = roster?.club?.saved_lineup;
    const missing = !Array.isArray(lineup) || lineup.length === 0;
    next.hidden = !missing; noLineup = missing; if (!missing && lastQ.state === "not_queued") join.disabled = false; applyJoin();
    next.textContent = missing ? "Antes de jugar el ranking: en tu plantel equipá habilidades y guardá una alineación de uno a tres individuos. Después volvé acá y buscá rival." : "";
  } catch { next.hidden = true; }
}
async function refresh() { try { showQueue(await call("GET", "/me/queue"), true); } catch { if (!ratingBox.textContent.includes("sesión válida")) queueBox.textContent = "Necesitás una sesión válida."; } }
join.onclick = async () => { showQueue(await call("POST", "/me/queue")); };
leave.onclick = async () => { showQueue(await call("DELETE", "/me/queue")); };
ready.onclick = async () => {
  ready.disabled = true;
  try {
    const roster = await call("GET", "/me/roster");
    const choices = roster?.club?.saved_lineup;
    if (!Array.isArray(choices) || choices.length === 0) { queueBox.textContent = "Guardá una alineación en tu plantel antes de confirmar."; ready.disabled = false; return; }
    const r = await fetch("/me/queue/ready", { method: "POST", headers: json, credentials: "same-origin", body: JSON.stringify({ choices }) });
    const body = await r.json().catch(() => ({ state: "start_failed" }));
    showQueue(r.ok ? body : { state: "start_failed" });
    if (!r.ok) ready.disabled = false;
  } catch { if (!ratingBox.textContent.includes("sesión válida")) queueBox.textContent = "Necesitás una sesión válida."; ready.disabled = false; }
};
void call("GET", "/me/rating").then(showRating).catch(() => { ratingBox.textContent = "Necesitás una sesión válida."; queueBox.replaceChildren(); });
void refresh(); void showNext(); setInterval(refresh, 3000); setInterval(showNext, 15000);
