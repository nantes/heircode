import type { GameMessage } from "./messages";
import { syntheticAvatarElement } from "./syntheticAvatar";
type Report = Extract<GameMessage, { type: "LabReport" }>["payload"];
export function renderHostedRoster(root: HTMLElement, report: Report) {
  root.replaceChildren();
  const heading = document.createElement("h2"); heading.textContent = "Tu plantel · solo consulta"; root.append(heading);
  const note = document.createElement("p"); note.textContent = `Día ${report.club?.day ?? "sin dato"} · Encuentros activos: ${report.active_matches ?? "sin dato"}. No se puede entrenar, equipar ni buscar rival desde este panel.`; root.append(note);
  for (const unit of report.units ?? []) {
    const article = document.createElement("article"); article.dataset.unitId = String(unit.id);
    Object.assign(article.style, { borderTop: "1px solid #647080", padding: "12px 0", overflowWrap: "anywhere" });
    {
      const life0 = report.club?.units.find((item) => item.id === unit.id);
      const avatar = syntheticAvatarElement({
        id: String(unit.id),
        shape: unit.shape,
        genes: { hp: unit.genes?.hp_gen ?? 100, speed: unit.genes?.speed_gen ?? 10, power: unit.genes?.power_gen ?? 20, energy: unit.genes?.energy_gen ?? 30 },
        chipEquipped: !!report.chips?.some((chip) => chip.entity_id === unit.id && !chip.destroyed && !!chip.ability),
        mutation: life0?.mutation ?? null,
        stage: report.club && life0 && report.club.day < life0.adult_at ? "infant" : "adult",
        fatigue: !!(report.club && life0 && report.club.day < life0.fatigue_until),
        damage: life0 ? Math.max(0, Math.min(3, 2 - life0.condition)) : 0,
      }, 64);
      avatar.style.float = "right";
      avatar.style.margin = "0 0 4px 8px";
      if (unit.life !== "alive") avatar.style.opacity = "0.4";
      article.append(avatar);
    }
    const name = document.createElement("h3"); name.textContent = `#${unit.id} · ${unit.shape}`;
    const state = document.createElement("p"); state.textContent = `${unit.life === "dead" ? "Baja permanente" : unit.life === "alive" ? "Vivo" : "Estado no disponible"}${unit.retired ? " · Retirado" : ""}${unit.locked ? " · En encuentro" : ""}`;
    article.append(name, state);
    const chips = report.chips?.filter(chip => chip.entity_id === unit.id && !chip.destroyed) ?? [];
    const equipment = document.createElement("p"); equipment.textContent = chips.length ? chips.map(chip => `Chip ${String(chip.id).match(/(\d+)$/)?.[1] ?? chip.id}: ${chip.ability ?? "sin habilidad"}`).join(" · ") : "Sin chip activo asignado"; article.append(equipment);
    const life = report.club?.units.find(item => item.id === unit.id);
    if (life) { const age = document.createElement("p"); age.textContent = `Edad: ${report.club!.day - life.born} · Forma: ${life.condition}/2 · ${life.training ? "Entrenando" : "Sin entrenamiento activo"}`; article.append(age); }
    root.append(article);
  }
  if (report.last) {
    const history = document.createElement("p"); const outcome = report.last.outcome.message;
    history.textContent = `Último encuentro guardado: ${report.last.id}. ${outcome.type === "MatchDraw" ? "Empate" : "Resultado registrado"}.`; root.append(history);
    for (const chip of report.last_equipment ?? []) { const item = document.createElement("p"); item.textContent = `Equipo usado por #${chip.entity_id}: ${chip.ability} · ${chip.destroyed ? "Chip perdido" : "Chip conservado"}`; root.append(item); }
  }
}
export function createHostedRoster(playerId: string, parent: HTMLElement) {
  const section = document.createElement("section"); section.id = "hosted-roster"; Object.assign(section.style, { padding: "16px", background: "#202833", color: "white", font: "16px system-ui", lineHeight: "1.5" });
  const refresh = document.createElement("button"); refresh.textContent = "Consultar plantel guardado"; refresh.style.minHeight = "48px";
  const status = document.createElement("p"); status.setAttribute("role", "status");
  const content = document.createElement("div"); section.append(refresh, status, content); parent.append(section);
  let pending = false; let generation = 0;
  const load = async () => {
    if (pending) return; pending = true; const requestGeneration=generation; refresh.disabled = true; content.replaceChildren(); status.textContent = "Consultando plantel…";
    try {
      const response = await fetch("/me/roster", { credentials: "same-origin", cache: "no-store", signal: AbortSignal.timeout(10_000) });
      if (!response.ok) throw Error();
      const report: Report = await response.json();
      if(requestGeneration!==generation)return;
      if (report.player !== playerId || report.error || !Array.isArray(report.units)) throw Error();
      renderHostedRoster(content, report); status.textContent = "Plantel confirmado por el servidor. Solo consulta.";
    } catch { if(requestGeneration!==generation)return;content.replaceChildren(); status.textContent = "No se pudo confirmar el plantel. No se cambió nada. Podés volver a consultar."; }
    finally { pending = false; refresh.disabled = false; }
  };
  refresh.onclick = () => { void load(); };
  return { load, invalidate: () => { generation++;content.replaceChildren(); status.textContent = "Plantel sin confirmar tras perder la conexión. Consultá de nuevo antes de usarlo."; } };

}
