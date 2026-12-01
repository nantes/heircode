// Local page for rating display + ranked queue: pair found -> ready with the saved lineup -> encounter created by the server.
// Local/isolated only. The match screen itself (turns, frozen notice) is not part of this page.
type Season = { matches: number; min_matches: number; ends_at_utc: number; eligible: number; min_eligible: number; projected_band: string | null; last_season: { band_before: string; band_after: string; matches: number } | null };
type Rating = { state: "ok"; rating: number; band: string; provisional_note: string | null; days_absent: number; grace_days_left: number; decayed_points: number; season?: Season } | { state: "unavailable"; reason: string };
type Queue = { state: "not_queued" } | { state: "waiting"; waited_secs: number; window: number } | { state: "no_rival_now" } | { state: "disconnected" } | { state: "rival_left" } | { state: "pair_found"; rival_rating: number; you_ready: boolean; rival_ready: boolean } | { state: "match_started"; match_id: string } | { state: "start_failed" } | { state: "unavailable"; reason: string };
const root = document.getElementById("rq-root")!;
Object.assign(document.body.style, { margin: "0", background: "#15181d", color: "#f1f3f6", font: "17px system-ui", lineHeight: "1.5" });
Object.assign(root.style, { maxWidth: "560px", margin: "auto", padding: "24px" });
const h = (tag: string, id?: string): any => { const e = document.createElement(tag); if (id) e.id = id; return e; };
const title = h("h1"); title.textContent = "Meow · ranking y cola";
const note = h("p"); note.textContent = "Versión local de prueba. Cuando los dos estén listos, el servidor crea el encuentro.";
const ratingBox = h("section", "rq-rating"); const queueBox = h("section", "rq-queue"); queueBox.setAttribute("role", "status");
const join = h("button", "rq-join"); join.textContent = "Buscar rival";
const leave = h("button", "rq-leave"); leave.textContent = "Cancelar búsqueda";
const ready = h("button", "rq-ready"); ready.textContent = "Listo con mi alineación guardada"; ready.hidden = true;
for (const b of [join, leave, ready]) Object.assign(b.style, { minHeight: "48px", padding: "12px 18px", margin: "12px 12px 0 0", font: "inherit", borderRadius: "4px", cursor: "pointer" });
for (const b of [join, ready]) Object.assign(b.style, { background: "#e8c25a", color: "#15181d", border: "none", fontWeight: "700" });
Object.assign(leave.style, { background: "transparent", color: "#f1f3f6", border: "1px solid #4a5568" });
for (const s of [ratingBox, queueBox]) Object.assign(s.style, { background: "#222833", padding: "16px", borderRadius: "8px", margin: "16px 0" });
const open = h("a", "rq-open"); open.textContent = "Abrir la partida"; open.href = "/?hosted=1"; open.hidden = true; 
Object.assign(open.style, { display: "inline-block", minHeight: "48px", padding: "12px 18px", margin: "12px 12px 0 0", background: "#e8c25a", color: "#15181d", borderRadius: "4px", textDecoration: "none", boxSizing: "border-box" }); open.style.display = "none";
const next = h("div", "rq-next"); Object.assign(next.style, { margin: "8px 0", color: "#e8c25a" }); next.hidden = true;
const roster = h("a", "rq-roster"); roster.textContent = "Mi plantel (criar, entrenar, equipar, alineación)"; roster.href = "/?hosted=1&roster=1";
Object.assign(roster.style, { display: "inline-block", margin: "12px 0 0 0", color: "#bff2ff" });
const logout = h("button", "rq-logout"); logout.textContent = "Cerrar sesión";
Object.assign(logout.style, { padding: "6px 0", margin: "28px 0 0 0", font: "14px system-ui", display: "block", background: "none", border: "none", color: "#8b95a5", textDecoration: "underline", cursor: "pointer" });
logout.onclick = async () => {
  logout.disabled = true; logout.textContent = "Cerrando…";
  let confirmed = false;
  try { const r = await fetch("/session/logout", { method: "POST", credentials: "same-origin", cache: "no-store" }); confirmed = r.status === 204 || r.status === 401; } catch { confirmed = false; }
  if (!confirmed) { logout.disabled = false; logout.textContent = "Cerrar sesión"; const m = h("p", "rq-logout-error"); m.setAttribute("role", "alert"); m.textContent = "No se pudo confirmar el cierre de sesión. Probá de nuevo."; logout.after(m); return; }
  const done = h("p", "rq-logged-out"); done.setAttribute("role", "status"); done.textContent = "Sesión cerrada en este dispositivo. Para volver a entrar necesitás una invitación o tu contraseña.";
  root.replaceChildren(done);
};
root.append(title, note, ratingBox, queueBox, next, join, leave, ready, open, h("br"), roster, logout);
const json = { "Content-Type": "application/json" };
async function call(method: string, path: string) { const r = await fetch(path, { method, headers: method === "GET" ? {} : json, credentials: "same-origin" }); if (r.status === 401) throw new Error("session"); return r.json(); }
function showRating(r: Rating) {
  if (r.state !== "ok") { ratingBox.textContent = "Rating no disponible por ahora."; return; }
  ratingBox.textContent = "";
  const line = (id: string, text: string, css = "") => { const d = document.createElement("div"); if (id) d.id = id; d.textContent = text; if (css) d.style.cssText = css; ratingBox.appendChild(d); };
  line("rq-rating-head", `Rating ${r.rating} · Banda ${r.band}`, "font-size:26px;font-weight:700;margin-bottom:6px");
  const decay = r.decayed_points > 0 ? `Perdiste ${r.decayed_points} puntos por ${r.days_absent} días sin jugar.` : r.grace_days_left > 0 ? `Te quedan ${r.grace_days_left} días de gracia sin perder puntos.` : "";
  if (decay) line("rq-rating-decay", decay);
  if (r.provisional_note) line("rq-rating-prov", r.provisional_note + (r.band === "B" ? " Los jugadores nuevos empiezan en la banda B." : ""), "color:#b8c0cc;font-size:15px;margin-top:4px");
  line("rq-rating-band", "La banda solo cambia al cierre de temporada.", "color:#b8c0cc;font-size:15px;margin-top:4px");
  const se = r.season; if (!se) return;
  const need = Math.max(0, se.min_matches - se.matches);
  const proj = need > 0 ? `te faltan ${need} partidas para poder cambiar de banda.` : se.projected_band ? `si cerrara hoy, quedarías en banda ${se.projected_band}.` : `aún no hay jugadores clasificados suficientes (${se.eligible}/${se.min_eligible}) para cambiar bandas.`;
  line("season-current", `Temporada actual: ${se.matches}/${se.min_matches} partidas, cierra el ${new Date(se.ends_at_utc * 1000).toISOString().slice(0, 10)} (UTC); ${proj}`);
  const ls = se.last_season;
  if (ls) line("season-last", `Temporada anterior: ${ls.band_before === "B" && ls.band_after === "A" ? "subiste a la banda A" : ls.band_before === "A" && ls.band_after === "B" ? "bajaste a la banda B" : `seguiste en la banda ${ls.band_after}`} (${ls.matches} partidas jugadas).`);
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
  join.disabled = q.state === "waiting" || q.state === "pair_found" || q.state === "rival_left" || q.state === "match_started"; leave.disabled = q.state !== "waiting" && q.state !== "pair_found" && q.state !== "rival_left" && q.state !== "match_started";
  open.hidden = q.state !== "match_started"; open.style.display = q.state === "match_started" ? "inline-block" : "none";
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
async function refresh() { try { showQueue(await call("GET", "/me/queue"), true); } catch { queueBox.textContent = "Necesitás una sesión válida."; } }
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
  } catch { queueBox.textContent = "Necesitás una sesión válida."; ready.disabled = false; }
};
void call("GET", "/me/rating").then(showRating).catch(() => { ratingBox.textContent = "Necesitás una sesión válida."; });
void refresh(); void showNext(); setInterval(refresh, 3000); setInterval(showNext, 15000);
