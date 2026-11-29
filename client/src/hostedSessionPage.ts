import { HostedSession, type HostedPhase } from "./hostedSession";
import type { Envelope, GameState } from "./messages";
const root = document.getElementById("hosted-session-root")!;
Object.assign(document.body.style, { margin: "0", background: "#15181d", color: "#f1f3f6", font: "17px system-ui", lineHeight: "1.5" });
Object.assign(root.style, { maxWidth: "680px", margin: "auto", padding: "24px" });
const title = document.createElement("h1"); title.textContent = "Meow · conexión autenticada";
const scope = document.createElement("p"); scope.textContent = "Comprobación del cliente web. No es la pantalla final del juego. No crea cuentas ni partidas.";
const account = document.createElement("p"); account.id = "session-account";
const status = document.createElement("p"); status.id = "session-status"; status.setAttribute("role", "status");
const details = document.createElement("pre"); details.id = "session-snapshot"; Object.assign(details.style, { whiteSpace: "pre-wrap", background: "#222833", padding: "16px", borderRadius: "8px" });
const notice = document.createElement("p"); notice.id = "session-notice"; notice.setAttribute("role", "status"); notice.hidden = true;
const end = document.createElement("button"); end.id = "session-end-turn"; end.textContent = "Terminar turno confirmado"; end.disabled = true;
const reload = document.createElement("button"); reload.textContent = "Volver a consultar la sesión"; reload.onclick = () => location.reload();
for (const button of [end, reload]) Object.assign(button.style, { display: "block", minHeight: "48px", padding: "12px 18px", margin: "16px 0", font: "inherit", maxWidth: "100%" });
root.append(title, scope, account, status, notice, details, end, reload);
let session: HostedSession; let state: GameState | null = null; let phase: HostedPhase = "connecting"; let opponentAway = false; let result = "";
function render() {
  const labels: Record<HostedPhase, string> = {
    finished: "Encuentro terminado. No se inicia otra partida automáticamente.",
    idle: "Cuenta conectada, sin partida activa. La preparación de plantel todavía no está disponible aquí.",
    connecting: "Comprobando cuenta y conexión…", syncing: "Consultando el estado confirmado. Acciones detenidas.",
    ready: "Estado confirmado recibido.", pending: "Acción enviada. Esperando confirmación, sin reenviar.",
    disconnected: "Sin confirmación o conexión. No se reenvió ninguna acción. Volvé a consultar antes de jugar.",
  };
  status.textContent = labels[phase];
  notice.hidden = !(opponentAway || result);
  notice.textContent = result ? result : opponentAway ? "Tu rival se desconectó. El encuentro está en pausa: si no vuelve a tiempo, se rinde y ganás vos." : "";
  const ownTurn = state?.teams?.some((team) => (import.meta.env.VITE_MEOW_HOTSEAT === "1" || team.player_id === session?.playerId) && team.entities.some((unit) => unit.id === state?.current_turn && unit.hp > 0));
  end.disabled = phase !== "ready" || !ownTurn || opponentAway;
  details.hidden = !state;
  if (state) details.textContent = `Paso confirmado: ${state.tick}\nTurno: ${state.current_turn}\n${state.entities.map((unit) => `${unit.id}: ${unit.hp} HP · ${unit.ap} AP`).join("\n")}`;
}
void HostedSession.open(location).then((opened) => {
  session = opened; account.textContent = `Cuenta verificada: ${session.playerId}`;
  session.onPhase((next) => { phase = next; render(); });
  session.onMessage((env: Envelope) => {
    const m = env.message;
    if (m.type === "GameState") state = m.payload;
    if (m.type === "ActionRejected" && m.payload.entity_id === "opponent") opponentAway = m.payload.code === "OpponentDisconnected";
    if (m.type === "ActionRejected" && m.payload.entity_id === "match" && (m.payload.code === "MatchVoided" || m.payload.code === "MatchVoidedRestart")) { opponentAway = false; result = m.payload.code === "MatchVoidedRestart" ? "Encuentro anulado: el servidor se reinició y no volvieron los dos a tiempo. Sin cambios de ranking y tus unidades quedan como estaban." : "Encuentro anulado: ninguno de los dos volvió a tiempo. Sin cambios de ranking y tus unidades quedan como estaban."; }
    if (m.type === "GameOver") { opponentAway = false; result = m.payload.winner_id === session.playerId ? "Ganaste el encuentro." : "Perdiste el encuentro."; }
    render();
  });
  end.onclick = () => {
    if (!state || end.disabled) return;
    session.sendMessage({ sender_id: session.playerId, message: { type: "Action", payload: { entity_id: state.current_turn, action_type: { kind: "EndTurn", data: null } } } });
  };
}).catch(async (error: Error) => {
  // No active encounter: if the last one was annulled (both absent, or our own restart), say so. Read-only lookup.
  try {
    const r = await fetch(`${location.origin}/me/last-voided`, { credentials: "same-origin", cache: "no-store" });
    const v = r.ok ? await r.json() : null;
    if (v && v.state === "voided") {
      status.textContent = v.reason === "server_restart_nobody_returned"
        ? "Encuentro anulado: el servidor se reinició y no volvieron los dos a tiempo."
        : "Encuentro anulado: ninguno de los dos volvió a tiempo.";
      notice.hidden = false; notice.textContent = "Sin cambios de ranking. Tus unidades quedan como estaban.";
      return;
    }
  } catch { /* fall through to the generic message */ }
  status.textContent = error.message === "Session required" ? "Necesitás una sesión válida. No se abrió conexión de juego." : "No se pudo comprobar la cuenta. No se abrió conexión de juego.";
  details.textContent = "Sin cambios en plantel ni partidas.";
});
render();
