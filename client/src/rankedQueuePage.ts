// Local demo of rating display + presence queue. Simulation only: finding a pair never starts a match.
type Rating = { state: "ok"; rating: number; band: string; provisional_note: string | null; days_absent: number; grace_days_left: number; decayed_points: number } | { state: "unavailable"; reason: string };
type Queue = { state: "not_queued" } | { state: "waiting"; waited_secs: number; window: number } | { state: "no_rival_now" } | { state: "disconnected" } | { state: "rival_left" } | { state: "pair_found"; rival_rating: number } | { state: "unavailable"; reason: string };
const root = document.getElementById("rq-root")!;
Object.assign(document.body.style, { margin: "0", background: "#15181d", color: "#f1f3f6", font: "17px system-ui", lineHeight: "1.5" });
Object.assign(root.style, { maxWidth: "560px", margin: "auto", padding: "24px" });
const h = (tag: string, id?: string): any => { const e = document.createElement(tag); if (id) e.id = id; return e; };
const title = h("h1"); title.textContent = "Meow · ranking y cola";
const note = h("p"); note.textContent = "Demostración local. Encontrar rival no inicia ninguna partida.";
const ratingBox = h("section", "rq-rating"); const queueBox = h("section", "rq-queue"); queueBox.setAttribute("role", "status");
const join = h("button", "rq-join"); join.textContent = "Buscar rival";
const leave = h("button", "rq-leave"); leave.textContent = "Cancelar búsqueda";
for (const b of [join, leave]) Object.assign(b.style, { minHeight: "48px", padding: "12px 18px", margin: "12px 12px 0 0", font: "inherit" });
for (const s of [ratingBox, queueBox]) Object.assign(s.style, { background: "#222833", padding: "16px", borderRadius: "8px", margin: "16px 0" });
root.append(title, note, ratingBox, queueBox, join, leave);
const json = { "Content-Type": "application/json" };
async function call(method: string, path: string) { const r = await fetch(path, { method, headers: method === "GET" ? {} : json, credentials: "same-origin" }); if (r.status === 401) throw new Error("session"); return r.json(); }
function showRating(r: Rating) {
  if (r.state !== "ok") { ratingBox.textContent = "Rating no disponible por ahora."; return; }
  const decay = r.decayed_points > 0 ? ` Perdiste ${r.decayed_points} puntos por ${r.days_absent} días sin jugar.` : r.grace_days_left > 0 ? ` Te quedan ${r.grace_days_left} días de gracia sin perder puntos.` : "";
  ratingBox.textContent = `Rating ${r.rating} · banda ${r.band}.${decay}${r.provisional_note ? " " + r.provisional_note : ""}`;
}
function showQueue(q: Queue, fromPoll = false) {
  // The server reports no_rival_now / disconnected once; keep that message until the player acts again.
  if (fromPoll && q.state === "not_queued" && (queueBox.dataset.state === "no_rival_now" || queueBox.dataset.state === "disconnected")) return;
  const text: Record<string, string> = {
    not_queued: "No estás en la cola.",
    waiting: q.state === "waiting" ? `Buscando rival de rating parecido… ${q.waited_secs} s (margen ±${Math.round(q.window)}).` : "",
    no_rival_now: "No hay rival de rating parecido ahora. Podés volver a buscar más tarde.",
    rival_left: "Tu rival salió. Seguís en la cola y buscamos otro.",
    disconnected: "Se perdió la conexión mientras buscabas y saliste de la cola. Volvé a buscar.",
    pair_found: q.state === "pair_found" ? `Rival encontrado (rating ${q.rival_rating}). Simulación: no se inicia partida; el inicio real depende del ciclo de vida de partidas.` : "",
    unavailable: "Cola no disponible por ahora.",
  };
  queueBox.textContent = text[q.state] ?? "";
  queueBox.dataset.state = q.state;
  join.disabled = q.state === "waiting" || q.state === "pair_found" || q.state === "rival_left"; leave.disabled = q.state !== "waiting" && q.state !== "pair_found" && q.state !== "rival_left";
}
async function refresh() { try { showQueue(await call("GET", "/me/queue"), true); } catch { queueBox.textContent = "Necesitás una sesión válida."; } }
join.onclick = async () => { showQueue(await call("POST", "/me/queue")); };
leave.onclick = async () => { showQueue(await call("DELETE", "/me/queue")); };
void call("GET", "/me/rating").then(showRating).catch(() => { ratingBox.textContent = "Necesitás una sesión válida."; });
void refresh(); setInterval(refresh, 3000);
