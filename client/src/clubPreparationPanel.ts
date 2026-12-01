import { mutationLine } from "./mutationLabel";
import { syntheticAvatarElement } from "./syntheticAvatar";
import { arrangeClubWorkspace, clubModeLabel } from "./clubWorkspace";
import { addCycleDecision, plural } from "./clubDecision";
const shapeName = (shape: string) => ({ triangle: "Filo", square: "Placa", circle: "Orbe" } as Record<string, string>)[shape] || shape;
const chipName = (id: string) => `Chip ${id.match(/(\d+)$/)?.[1] ?? id}`;
const skillShort = (sk: string) => sk.replace(/^(Filo|Placa|Orbe)/, "");
import type { GameMessage, SkillType } from "./messages";
import { deploymentSlots, readSavedPreparation, reconcileOrder, shiftIndividual } from "./preparation";
import { skillDescriptions, skillRulesNote } from "./skillDescriptions";
import { lineupFacts } from "./lineupFacts";

export type ClubReportPayload = Extract<GameMessage, { type: "LabReport" }>["payload"];
export type TrialChoice = { individual_id: string; ability: SkillType };

export interface ClubPreparationCallbacks {
  mode: "local_trial" | "portable_club" | "hosted_club";
  onInspect: () => void | Promise<void>;
  onEquip: (entityId: number, chipId: string | null, ability: SkillType | null) => void | Promise<void>;
  onClubAction: (payload: {
    expected_day: number;
    action: string;
    first: number | null;
    second: number | null;
    ability: SkillType | null;
    deployment_order?: number[];
  }) => void | Promise<void>;
  onSaveLineup: (expectedDay: number, choices: TrialChoice[]) => void | Promise<void>;
  onStartPractice: (choices: TrialChoice[], expectedDay: number | null, freePractice?: boolean) => void | Promise<void>;
  onStartTrialJoin?: (choices: TrialChoice[]) => void;
  onExitPortable?: () => void;
  onReloadPage?: () => void;
}

export function renderClubPreparationPanel(
  containerParent: HTMLElement,
  clientId: string,
  report: ClubReportPayload,
  callbacks: ClubPreparationCallbacks,
): HTMLElement {
  const isPortable = callbacks.mode === "portable_club";
  const isHosted = callbacks.mode === "hosted_club";
  const isClubWorkspace = isPortable || isHosted;

  const previousPanel = document.getElementById("saved-trial-editor");
  const previousScroll = previousPanel?.scrollTop ?? 0;
  const openUnitIds = [
    ...(previousPanel?.querySelectorAll<HTMLDetailsElement>("details[id^=club-unit-][open]") || []),
  ].map((d) => d.id);
  const openSectionIds = [
    ...(previousPanel?.querySelectorAll<HTMLDetailsElement>("details[id][open]") || []),
  ].map((d) => d.id);
  previousPanel?.remove();

  const panel = document.createElement("section");
  panel.id = "saved-trial-editor";
  if (isHosted) {
    Object.assign(panel.style, {
      position: "relative",
      width: "calc(100% - 24px)",
      maxWidth: "1100px",
      margin: "12px auto",
      background: "#f4efec",
      color: "#251f21",
      padding: "20px",
      boxSizing: "border-box",
      font: "16px system-ui",
      borderRadius: "12px",
    });
  } else {
    Object.assign(panel.style, {
      position: "fixed",
      inset: "16px",
      maxWidth: "540px",
      maxHeight: "90vh",
      overflowY: "auto",
      zIndex: "100",
      background: "#f4efec",
      color: "#251f21",
      padding: "20px",
      font: "16px sans-serif",
      borderRadius: "12px",
    });
  }

  const heading = document.createElement("h2");
  heading.textContent = isClubWorkspace
    ? report.club
      ? "Tu club de Meow"
      : "Prepará tu equipo para una práctica local"
    : "Elegí individuos y habilidades";
  panel.append(heading);

  if (isHosted) {
    const accountLine = document.createElement("p");
    accountLine.id = "hosted-club-account";
    accountLine.textContent = "Sesión privada verificada";
    accountLine.style.fontWeight = "600";
    panel.append(accountLine);
  }

  if (isClubWorkspace) {
    const goal = document.createElement("section");
    goal.id = "practice-purpose";
    const text = document.createElement("p");
    text.textContent = isHosted
      ? "Prepará tu plantel guardado: criá, equipá y guardá tu alineación. Con ella entrás a la cola de ranking."
      : "Armá tu equipo y probá cómo se ayudan tus personajes contra un rival automático.";
    text.style.fontSize = "18px";
    const step = document.createElement("p");
    step.textContent =
      "Elegí de uno a tres adultos disponibles y jugá el próximo encuentro. Abrí cada ficha para formar, comparar genes o cambiar equipo.";
    const details = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = isHosted ? "Cómo se juega el ranking" : "Objetivo y límites del boceto";
    const limits = document.createElement("p");
    limits.textContent = isHosted
      ? "Ranking: buscá rival en la cola. El rival es otro jugador de nivel parecido; si no hay nadie, la cola te lo dice. El modo local contra bots de abajo es aparte y no mueve tu ranking. En ambos, las bajas son permanentes y no hay reposición automática."
      : "Eliminá al equipo rival. Probá movimiento y habilidades, sin una combinación obligatoria. No hay búsqueda por internet. Las bajas y chips perdidos se guardan. Este corte conecta crianza, formación y competición local. No es el juego completo.";
    details.append(summary, limits);
    goal.append(text, step, details);
    panel.append(goal);
  }

  const club = report.club;
  if (report.equipment_error) {
    const error = document.createElement("p");
    error.setAttribute("role", "alert");
    error.textContent = report.equipment_error;
    error.style.fontWeight = "bold";
    panel.append(error);
  }

  const lifeFor = (id: number) => club?.units.find((u) => u.id === id);
  const available = (id: number) => {
    const u = lifeFor(id);
    return (
      !u ||
      !club ||
      (club.day >= u.adult_at &&
        club.day < u.dies_at &&
        club.day >= u.unavailable_until &&
        !u.training)
    );
  };
  const manage = (
    action: string,
    first: number | null = null,
    second: number | null = null,
    ability: SkillType | null = null,
  ) =>
    void callbacks.onClubAction({
      expected_day: club?.day ?? 0,
      action,
      first,
      second,
      ability,
    });

  if (!club && isHosted) {
    const create = document.createElement("section");
    create.id = "club-create";
    const note = document.createElement("p");
    note.textContent = "Todavía no tenés club. Crearlo no borra nada: tus bichos actuales pasan a un club en Liga B (8 clubes, 7 jornadas, rivales bot).";
    const btn = document.createElement("button");
    btn.textContent = "Crear mi club (Liga B)";
    btn.style.minHeight = "44px";
    btn.onclick = () => {
      if (window.confirm("Se crea tu club con los bichos que ya tenés y entra en Liga B con bots. ¿Crear?")) manage("create_club");
    };
    create.append(note, btn);
    panel.append(create);
  }

  if (club) {
    const section = document.createElement("section");
    section.id = "club-calendar";
    const h = document.createElement("h3");
    h.textContent = `Tu plantel · día ${club.day}`;
    const clock = document.createElement("p");
    clock.textContent =
      "Días de actividad: nada envejece mientras no jugás. Vida total: 40 días de edad. Entrenar ocupa este día y bloquea competir. Cada combate cerrado o avance manual resuelve tareas y envejece TODO el plantel.";
    const next = document.createElement("button");
    next.textContent = "Resolver entrenamiento y avanzar un día";
    next.style.minHeight = "48px";
    next.onclick = () => manage("advance");
    const mode = document.createElement("p");
    mode.textContent = `Próximo: ${{ friendly: "amistoso", league: "liga", cup: "copa", championship: "campeonato" }[club.competition.mode] || club.competition.mode} · ${club.competition.table ? `Liga ${club.competition.table.tier}` : `División ${club.competition.division}`} · Temporada ${club.competition.season} · ${plural(club.competition.points,"punto","puntos")}`;
    if (isHosted) mode.textContent = "Los modos contra bots (amistoso, liga y copa locales) son práctica aparte: no cuentan para el ranking ni para tu banda.";
    section.append(h, mode, clock, next);

    const expiring = club.units.filter(
      (l) => club.day + 1 >= l.dies_at && (report.units || []).some((u) => u.id === l.id && u.life === "alive"),
    );
    if (expiring.length) {
      const warning = document.createElement("p");
      warning.textContent = `Próximo día: fin de vida de ${expiring.map((u) => "#" + u.id).join(", ")}. También pasa al cerrar un combate. No se puede deshacer y el chip equipado se pierde.`;
      warning.style.fontWeight = "bold";
      section.append(warning);
    }

    const closing = club.units
      .filter((l) => club.day < l.adult_at && (report.units || []).some((u) => u.id === l.id && u.life === "alive"))
      .map((l) => {
        const pending = l.training ? 1 : 0;
        return { l, missing: 2 - l.learned.length - pending, slots: l.adult_at - club.day - pending };
      })
      .filter((x) => x.missing > 0 && x.slots <= x.missing);
    for (const { l, missing, slots } of closing) {
      const closeNote = document.createElement("p");
      const state = l.learned.length === 0 ? "si cierra con 0/2 no podrá asignar equipo ni jugar; con 1/2 sí, con repertorio incompleto" : "si cierra con " + l.learned.length + "/2 podrá jugar con repertorio incompleto";
      closeNote.textContent = `Atención #${l.id}: madura en ${l.adult_at - club.day} día(s) y su repertorio se cierra. Cada habilidad lleva un día de entrenamiento: te quedan ${slots} para ${missing} faltante(s)${slots < missing ? ", no alcanza para 2/2" : ", solo alcanza si entrenás todos los días"}. ${state[0].toUpperCase() + state.slice(1)}. No se puede deshacer.`;
      closeNote.dataset.maturityWarning = String(l.id);
      closeNote.style.fontWeight = "bold";
      section.append(closeNote);
    }

    const competition = document.createElement("details");
    competition.id = "club-competition";
    const title = document.createElement("summary");
    title.textContent = isHosted ? "Modo local contra bots: liga, copa y amistoso (no cuenta para el ranking)" : "Liga, copa y rival local";
    title.style.minHeight = "44px";
    const score = document.createElement("p");
    const league = club.competition;
    score.textContent = `División ${league.division}/3 · Temporada ${league.season} · ${league.played}/6 partidos · ${league.points} puntos · Copas ${league.cups}`;
    const format = document.createElement("p");
    format.textContent =
      "Liga: victoria 3, empate 1, derrota 0. A 6 partidos: 12+ puntos asciende; 4 o menos desciende. Copa: semifinal y final, dos victorias seguidas. Sin premios ni mercado. Límite de 600 acciones por encuentro: si no hay eliminación, empate sin ganador. Liga alterna quién empieza. Liga/copa tienen otro club completo por fecha, sin reciclar al rival debilitado. División 3: 100HP/potencia 100%; 2: 105HP/104%; 1: 110HP/108%, 4AP y movimiento 1. No tabla compartida ni balance demostrado.";
    const table = league.table;
    if (table) {
      const rank = Math.max(1, table.standing.indexOf("Tu club") + 1);
      score.textContent = `Liga ${table.tier} · Temporada ${table.season} · jornadas jugadas ${table.round}/7 · puesto ${rank} de ${table.rows.length}${table.next ? ` · próximo rival: ${table.next}` : ""} · Copas ${league.cups}`;
      format.textContent = "Liga: victoria 3, empate 1, derrota 0. 7 jornadas en total, una contra cada rival. Al cerrar, los 2 primeros de B suben a A y los 2 últimos de A bajan a B. Los clubes marcados BOT completan la liga; es tu liga privada, no una competición compartida. Copa: semifinal y final, dos victorias seguidas. Campeonato: al cerrar la temporada, los 4 primeros de A y los 4 primeros de B juegan cuartos, semifinal y final; perder te elimina.";
    }
    competition.append(title, score, format);
    if (table) {
      const grid = document.createElement("table");
      grid.id = "league-table";
      grid.style.cssText = "border-collapse:collapse;width:100%;font-size:14px";
      const head = grid.insertRow();
      for (const h of ["#", "Club", "PJ", "G", "E", "P", "Pts"]) {
        const th = document.createElement("th");
        th.textContent = h;
        th.style.cssText = "text-align:left;padding:4px 6px;border-bottom:1px solid #444";
        head.append(th);
      }
      table.standing.forEach((name, i) => {
        const r = table.rows.find((x) => x.name === name);
        if (!r) return;
        const tr = grid.insertRow();
        const zone = table.tier === "B" ? i < 2 : i >= table.rows.length - 2;
        tr.style.background = r.bot ? "" : "rgba(76,201,192,.2)";
        tr.dataset.zone = zone ? (table.tier === "B" ? "ascenso" : "descenso") : "";
        const cells = [String(i + 1), r.bot ? `${r.name} (BOT)` : r.name, String(r.wins + r.draws + r.losses), String(r.wins), String(r.draws), String(r.losses), String(r.points)];
        cells.forEach((text, k) => {
          const td = tr.insertCell();
          td.textContent = text + (k === 1 && zone ? (table.tier === "B" ? " ▲" : " ▼") : "");
          td.style.cssText = "padding:4px 6px;border-bottom:1px solid #333" + (k === 6 ? ";font-weight:700" : "");
        });
      });
      const key = document.createElement("p");
      key.textContent = table.tier === "B" ? "▲ Zona de ascenso: puestos 1 y 2." : "▼ Zona de descenso: puestos 7 y 8.";
      competition.append(grid, key);
      if (table.history.length) {
        const hist = document.createElement("p");
        hist.textContent = "Historial: " + table.history.map((h) => `T${h.season} Liga ${h.tier} ${h.rank}º ${h.outcome}`).join(" · ");
        competition.append(hist);
      }
      if (league.champ_log && league.champ_log.length) {
        const cl = document.createElement("p");
        cl.id = "club-championship-log";
        cl.textContent = "Campeonatos anteriores: " + league.champ_log.join(" · ");
        competition.append(cl);
      }
    }
    for (const [m, label] of [
      ["friendly", "Amistoso"],
      ["league", "Liga"],
      ["cup", league.cup_round ? "Copa: final" : "Copa: semifinal"],
    ] as const) {
      const button = document.createElement("button");
      button.textContent = (league.mode === m ? "✓ " : "") + label;
      button.style.minHeight = "44px";
      button.onclick = () => manage(m);
      competition.append(button);
    }
    const champ = league.championship;
    if (champ) {
      const names = ["Cuartos", "Semifinal", "Final"];
      const box = document.createElement("details");
      box.id = "club-championship";
      box.open = !champ.champion;
      const head = document.createElement("summary");
      head.textContent = champ.champion ? `Campeonato de la liga T${champ.season}: campeón ${champ.champion}` : `Campeonato de la liga T${champ.season}: ${names[Math.min(champ.round, 2)]}`;
      box.append(head);
      champ.rounds.forEach((ties, r) => {
        const h = document.createElement("h4");
        h.textContent = names[Math.min(r, 2)];
        box.append(h);
        for (const t of ties) {
          const line = document.createElement("p");
          line.textContent = `${t.a.name} (Liga ${t.a.tier}) vs ${t.b.name} (Liga ${t.b.tier})${t.winner ? ` → ${t.winner}` : ""}`;
          box.append(line);
        }
      });
      const mine = !champ.champion && (champ.rounds[champ.round] || []).some((t) => !t.winner && (t.a.name === "Tu club" || t.b.name === "Tu club"));
      if (mine) {
        const go = document.createElement("button");
        go.textContent = (league.mode === "championship" ? "✓ " : "") + `Campeonato: ${names[Math.min(champ.round, 2)]}`;
        go.style.minHeight = "44px";
        go.onclick = () => manage("championship");
        box.append(go);
      } else if (!champ.champion) {
        const out = document.createElement("p");
        out.textContent = "Tu club no está en esta ronda. Los bots la juegan.";
        box.append(out);
      }
      competition.append(box);
    }
    if (!table && league.played === 0) {
      const join = document.createElement("button");
      join.textContent = "Pasar a la liga nueva (8 clubes, 7 jornadas)";
      join.style.minHeight = "44px";
      join.onclick = () => {
        if (window.confirm("Tu club entra en la Liga nueva con bots. Conserva bichos, bajas e historia; la liga vieja de 6 encuentros termina. Solo se puede ahora, entre temporadas. ¿Pasar?")) manage("join_league");
      };
      competition.append(join);
    }
    const rival = document.createElement("button");
    rival.textContent = "Generar otro rival local";
    rival.style.minHeight = "44px";
    rival.onclick = () => manage("rival");
    const explain = document.createElement("p");
    explain.textContent =
      "Solo cambia el rival amistoso. Liga/copa usan su calendario fijo y no se pueden sortear con este botón. Los clubes anteriores conservan sus pérdidas e historia.";
    competition.append(explain, rival);
    section.append(competition);

    if ((report.units || []).filter((u) => u.life === "alive" && !u.retired).length < 2) {
      const rebuild = document.createElement("button");
      rebuild.textContent = table ? "Reconstruir: 3 fundadores nuevos, tu liga sigue" : "Reconstruir: 3 fundadores nuevos y volver a división 3";
      rebuild.style.minHeight = "48px";
      rebuild.onclick = () => {
        if (
          window.confirm(
            table ? "No resucita ni borra muertos. Agrega 3 fundadores. Tu liga nueva, su tabla y tus puntos siguen donde están. ¿Reconstruir?" : "No resucita ni borra muertos. Agrega 3 fundadores, reinicia liga en división 3 y pierde el progreso competitivo actual. ¿Reconstruir?",
          )
        ) {
          manage("rebuild");
        }
      };
      section.append(rebuild);
    }

    const eligibleForBreed = (report.units || []).filter(
      (u) =>
        u.life === "alive" &&
        !u.retired &&
        available(u.id) &&
        (!lifeFor(u.id) || club.day >= lifeFor(u.id)!.fatigue_until),
    );
    if (eligibleForBreed.length >= 2) {
      const breeding = document.createElement("details");
      breeding.id = "club-breed-details";
      const label = document.createElement("summary");
      label.textContent = "Criar una nueva generación";
      label.style.minHeight = "44px";
      const selects = [document.createElement("select"), document.createElement("select")];
      for (const select of selects) {
        for (const u of eligibleForBreed) {
          const o = document.createElement("option");
          o.value = String(u.id);
          o.textContent = `#${u.id} · ${shapeName(u.shape)}`;
          select.append(o);
        }
        select.style.minHeight = "44px";
      }
      selects[0].setAttribute("aria-label", "Primer padre");
      selects[1].setAttribute("aria-label", "Segundo padre");
      selects[1].selectedIndex = 1;
      const breed = document.createElement("button");
      breed.textContent = "Cruzar estos dos bichos";
      breed.style.minHeight = "48px";
      breed.onclick = () => manage("breed", Number(selects[0].value), Number(selects[1].value));
      const consequence = document.createElement("p");
      consequence.textContent =
        "Ambos de baja 2 días y cansados 2 más. La cría tarda 4 días en madurar. Entrenarla abre hasta 2 habilidades; lo que no forme de infante no se abre después. Plantel máximo 12.";
      const projection = document.createElement("section");
      projection.id = "club-breed-projection";
      projection.setAttribute("aria-live", "polite");
      const refresh = () => {
        addCycleDecision(
          projection,
          report,
          selects.map((s) => Number(s.value)),
        );
        breed.disabled = selects[0].value === selects[1].value;
      };
      for (const select of selects) select.onchange = refresh;
      refresh();
      breeding.append(label, ...selects, projection, consequence, breed);
      section.append(breeding);
    }

    const history = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = "Historial del plantel";
    history.append(summary);
    for (const line of club.journal) {
      const p = document.createElement("p");
      p.textContent = line;
      history.append(p);
    }
    section.append(history);
    panel.append(section);
  }

  const note = document.createElement("p");
  note.textContent = report.equipment_mode
    ? report.equipment_error ||
      "Equipo real de laboratorio: asigná chips de clase a tus individuos. Una habilidad activa por chip en este corte. Muerte pierde chip, supervivencia lo conserva. Solo datos de prueba, sin economía ni extracción guardada."
    : report.error
      ? report.error
      : "Roster local de laboratorio. Elegí de uno a tres individuos vivos y una habilidad para cada uno. Podés entrar con supervivientes sin rellenar el equipo. No cambia genes ni equipa un chip real. El resultado sí se guarda en este laboratorio de prueba.";
  panel.append(note);

  if (club) {
    const map = document.createElement("details");
    map.id = "club-friendly-map";
    const title = document.createElement("summary");
    title.textContent = isHosted ? "Mapa del modo local (no aplica al ranking)" : "Mapa del amistoso";
    const mapNote = document.createElement("p");
    mapNote.textContent = `${club.friendly_walls ? "Muros destructibles" : "Tablero abierto"}. Solo amistosos. Muros 30HP: bloquean paso; romperlos deja escombro con cobertura 30%. Mismas reglas, bajas permanentes y un día para todo el plantel. Liga/copa no cambian.`;
    map.append(title, mapNote);
    for (const [action, label, on] of [
      ["walls_off", "Tablero abierto", false],
      ["walls_on", "Muros destructibles", true],
    ] as const) {
      const b = document.createElement("button");
      b.textContent = (!!club.friendly_walls === on ? "✓ " : "") + label;
      b.style.minHeight = "44px";
      b.onclick = () => manage(action);
      map.append(b);
    }
    panel.querySelector("#club-calendar")?.append(map);
    if (!map.parentElement) panel.append(map);
  }

  if (report.equipment_mode && report.last_equipment?.length) {
    const last = document.createElement("section");
    last.id = "equipment-consequences";
    const title = document.createElement("h3");
    title.textContent = "Equipo tras el último encuentro";
    last.append(title);
    for (const c of report.last_equipment) {
      const p = document.createElement("p");
      p.textContent = `Individuo #${c.entity_id} · ${chipName(String(c.chip_id))}: ${c.destroyed ? "destruido con la baja, no se puede reutilizar" : "conservado"}`;
      last.append(p);
    }
    panel.append(last);
  }

  if (report.equipment_mode) {
    const inventory = document.createElement("details");
    const headingInv = document.createElement("summary");
    headingInv.textContent = "Inventario de chips de prueba";
    headingInv.style.minHeight = "44px";
    inventory.append(headingInv);
    for (const c of report.chips || []) {
      const item = document.createElement("p");
      item.textContent = `${chipName(c.id)} · ${shapeName(c.class)} · ${c.destroyed ? "destruido" : c.entity_id !== null ? "asignado a #" + c.entity_id : "disponible"}`;
      inventory.append(item);
    }
    panel.append(inventory);
  }

  const rules = document.createElement("details");
  const rulesTitle = document.createElement("summary");
  rulesTitle.textContent = "Reglas de alcance, daño y esperas";
  rulesTitle.style.minHeight = "44px";
  const rulesText = document.createElement("p");
  rulesText.textContent = skillRulesNote;
  rules.append(rulesTitle, rulesText);
  panel.append(rules);

  let remembered: string | null = null;
  try {
    remembered = sessionStorage.getItem("meow-saved-preparation:" + clientId);
  } catch {}
  const restored = readSavedPreparation(remembered, report.units || []).filter((c) =>
    available(Number(c.individual_id)),
  );
  if (report.equipment_mode) {
    for (const choice of restored) {
      const chip = report.chips?.find((c) => String(c.entity_id) === choice.individual_id && !c.destroyed);
      if (chip?.ability) choice.ability = chip.ability;
    }
    for (let n = restored.length - 1; n >= 0; n--) {
      if (!report.chips?.some((c) => String(c.entity_id) === restored[n].individual_id && !c.destroyed)) {
        restored.splice(n, 1);
      }
    }
  }

  const selected = new Map<string, SkillType>(restored.map((c) => [c.individual_id, c.ability]));
  let order: string[] = restored.map((c) => c.individual_id);
  if (club?.saved_lineup && !remembered) {
    const saved = readSavedPreparation(JSON.stringify(club.saved_lineup), report.units || []).filter((c) =>
      available(Number(c.individual_id)),
    );
    for (const choice of saved) {
      const chip = report.chips?.find((c) => String(c.entity_id) === choice.individual_id && !c.destroyed);
      if (chip?.ability) selected.set(choice.individual_id, chip.ability);
    }
    order = saved.map((c) => c.individual_id).filter((id) => selected.has(id));
  }

  const persistence = document.createElement("p");
  persistence.textContent = report.equipment_mode
    ? "Los chips se guardan. Guardar alineación conserva individuos y orden al reabrir; se revisan bajas, tareas y equipo antes de entrar. El orden sin guardar queda en esta pestaña. Las posiciones se guardan al elegirlas."
    : "Recuerda selección, habilidades y orden en esta pestaña. Al consultar de nuevo se descartan muertos, retirados, bloqueados o IDs que ya no están. No guarda equipo real ni reemplaza la validación del servidor.";
  panel.append(persistence);

  const livingCount = (report.units || []).filter((u) => u.life === "alive" && !u.retired).length;
  const readyCount = (report.units || []).filter(
    (u) =>
      u.life === "alive" &&
      !u.retired &&
      !u.locked &&
      available(u.id) &&
      (!report.equipment_mode ||
        report.chips?.some((c) => c.entity_id === u.id && !c.destroyed && !!c.ability)),
  ).length;

  const orderPanel = document.createElement("section");
  orderPanel.id = "saved-order";
  const renderOrder = () => {
    order = reconcileOrder(
      order,
      [...selected.keys()],
      (report.units || []).map((unit) => String(unit.id)),
    );
    if (order.length <= 3) {
      try {
        sessionStorage.setItem(
          "meow-saved-preparation:" + clientId,
          JSON.stringify(order.map((individual_id) => ({ individual_id, ability: selected.get(individual_id)! }))),
        );
      } catch {}
    }
    const status = panel.querySelector<HTMLElement>('[role="status"]');
    if (status) {
      if (readyCount === 0) {
        status.textContent =
          livingCount === 0
            ? "Plantel agotado: no quedan individuos vivos disponibles. No hay reposición ni resurrección automática."
            : "Sin adultos equipados y disponibles para combatir hoy. Revisá bajas, formación, entrenamiento o chips.";
      } else {
        status.textContent =
          selected.size >= 1 && selected.size <= 3
            ? `${selected.size} ${selected.size===1?"individuo elegido":"individuos elegidos"}. Revisá habilidades y orden. No se añaden reemplazos. Quien termine el combate con 0 HP muere para siempre; quien sobreviva sigue en el plantel.`
            : `${selected.size} elegidos. Elegí de uno a tres. Quien termine el combate con 0 HP muere para siempre.`;
      }
    }
    const saveLineup = panel.querySelector<HTMLButtonElement>("#club-save-lineup");
    if (saveLineup) saveLineup.disabled = selected.size < 1 || selected.size > 3;
    const play = panel.querySelector<HTMLButtonElement>("[data-club-play]");
    if (play) play.disabled = readyCount === 0 || selected.size < 1 || selected.size > 3;
    orderPanel.replaceChildren();
    const headingOrder = document.createElement("h3");
    headingOrder.textContent = "Orden de activación y salida";
    orderPanel.append(headingOrder);

    const noteOrder = document.createElement("p");
    noteOrder.textContent =
      "Actúa todo tu equipo en este orden y después el rival. " +
      (club?.deployment?.length
        ? "Las posiciones guardadas se mantienen al cambiar el orden."
        : "Sin posiciones guardadas, la salida sigue el orden. Elegí una posición para fijar esta formación por individuo.") +
      " Orden y posiciones no cambian durante el encuentro.";
    orderPanel.append(noteOrder);

    order.forEach((id, index) => {
      const row = document.createElement("div");
      Object.assign(row.style, {
        display: "flex",
        alignItems: "center",
        gap: "8px",
        flexWrap: "wrap",
        marginBottom: "10px",
      });
      const label = document.createElement("span");
      label.textContent = `${index + 1}. #${id}`;
      row.append(label);
      if (club) {
        const position = document.createElement("select");
        position.setAttribute("aria-label", `Posición #${id}`);
        ["Origen (3,3)", "Derecha (4,3)", "Abajo (3,4)"].forEach((text, slot) => {
          const option = document.createElement("option");
          option.value = String(slot);
          option.textContent = text;
          position.append(option);
        });
        position.value = String(deploymentSlots(club.deployment || [], order)[index]);
        position.onchange = () =>
          void callbacks.onClubAction({
            expected_day: club.day,
            action: "deploy",
            first: Number(id),
            second: Number(position.value),
            ability: null,
            deployment_order: order.map(Number),
          });
        row.append(position);
      }
      for (const [delta, text] of [
        [-1, "Antes"],
        [1, "Después"],
      ] as const) {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = text;
        button.setAttribute("aria-label", `${text} #${id}`);
        button.disabled = index + delta < 0 || index + delta >= order.length;
        Object.assign(button.style, { minHeight: "44px", padding: "10px" });
        button.onclick = () => {
          order = shiftIndividual(order, id, delta);
          renderOrder();
        };
        row.append(button);
      }
      orderPanel.append(row);
    });
    const facts = lineupFacts(
      order,
      (id) => (report.units || []).find((u) => String(u.id) === id)?.shape,
      (id) => selected.get(id),
    );
    const factsBox = document.createElement("div");
    factsBox.id = "lineup-facts";
    if (facts.length === 0) {
      factsBox.textContent = "Sin individuos elegidos: no hay habilidades que mostrar.";
    } else {
      for (const f of facts) {
        const d = document.createElement("details");
        const sm = document.createElement("summary");
        sm.textContent = f.summary;
        d.append(sm);
        if (f.detail) {
          const p = document.createElement("p");
          p.textContent = f.detail;
          d.append(p);
        }
        factsBox.append(d);
      }
    }
    orderPanel.append(factsBox);
  };

  for (const unit of report.units || []) {
    const field = document.createElement("fieldset");
    Object.assign(field.style, {
      minWidth: "0",
      maxWidth: "100%",
      boxSizing: "border-box",
      overflowWrap: "anywhere",
    });
    const legend = document.createElement("legend");
    legend.textContent = `${{ triangle: "Filo", square: "Placa", circle: "Orbe" }[unit.shape] || unit.shape} · nº ${unit.id}`;
    field.append(legend);

    {
      const life0 = lifeFor(unit.id);
      const avatar = syntheticAvatarElement({
        id: String(unit.id),
        shape: unit.shape,
        genes: {
          hp: unit.genes?.hp_gen ?? 100,
          speed: unit.genes?.speed_gen ?? 10,
          power: unit.genes?.power_gen ?? 20,
          energy: unit.genes?.energy_gen ?? 30,
        },
        chipEquipped: !!report.chips?.some((c) => c.entity_id === unit.id && !c.destroyed && !!c.ability),
        mutation: life0?.mutation ?? null,
        stage: club && life0 && club.day < life0.adult_at ? "infant" : "adult",
        fatigue: !!(club && life0 && club.day < life0.fatigue_until),
        damage: life0 ? Math.max(0, Math.min(3, 2 - life0.condition)) : 0,
      }, 72);
      avatar.style.float = "right";
      avatar.style.margin = "0 0 4px 8px";
      if (unit.life !== "alive") avatar.style.opacity = "0.4";
      field.append(avatar);
    }

    const stats = document.createElement("p");
    stats.textContent =
      unit.life !== "alive"
        ? "No entra al combate."
        : unit.combat_hp !== undefined
          ? `Entrada al combate hoy (el HP ya incluye Forma): ${unit.combat_hp} HP · ${unit.combat_ap ?? 4} AP · potencia ${unit.power_percent ?? 100}% · movimiento hasta ${unit.move_range ?? 1} casilla(s)/AP.`
          : "Datos de entrada no disponibles: no asumir 100HP.";
    field.append(stats);
    if (unit.genes) {
      const g = document.createElement("p");
      g.textContent = `ADN: vida ${unit.genes.hp_gen.toFixed(1)} · velocidad ${unit.genes.speed_gen.toFixed(1)} · potencia ${unit.genes.power_gen.toFixed(1)} · energía ${unit.genes.energy_gen.toFixed(1)}`;
      field.append(g);
    }
    if (unit.generation !== undefined) {
      const lineage = document.createElement("p");
      lineage.textContent = `Generación ${unit.generation} · ${unit.parent_a_id && unit.parent_b_id ? `Padres #${unit.parent_a_id} y #${unit.parent_b_id}` : "Fundador"}`;
      field.append(lineage);
    }

    const life = lifeFor(unit.id);
    const mutationText = mutationLine(life?.mutation);
    if (mutationText) {
      const mutation = document.createElement("p");
      mutation.id = `unit-mutation-${unit.id}`;
      mutation.textContent = mutationText;
      field.append(mutation);
    }
    if (life && club) {
      const state = document.createElement("p");
      state.textContent = `Edad ${club.day - life.born}/40 · ${
        unit.life !== "alive"
          ? "Baja permanente"
          : club.day < life.adult_at
          ? `Infante: adulto en día ${life.adult_at}`
          : club.day >= life.dies_at
            ? "Fin de vida"
            : club.day < life.unavailable_until
              ? `De baja hasta día ${life.unavailable_until}`
              : life.training
                ? "Entrenando: no juega"
                : club.day < life.fatigue_until
                  ? `Cansado hasta día ${life.fatigue_until}`
                  : "Disponible"
      } · Forma ${life.condition}/2 · Repertorio ${life.learned.length}/2${club.day >= life.adult_at ? " (cerrado)" : " (en formación)"}`;
      field.append(state);

      if (unit.life === "alive" && club.day >= life.adult_at && club.day >= life.unavailable_until && !life.training) {
        const train = document.createElement("button");
        train.textContent = `Entrenar #${unit.id} (sube Forma, hoy no juega)`;
        const formNote = document.createElement("p");
        formNote.textContent = "Forma: +5% de HP por nivel (máximo 2, o sea +10%). Entrenar a un adulto lo retira ese día y sube Forma 1; cada día sin entrenar baja 1.";
        field.append(formNote);
        train.style.minHeight = "44px";
        train.onclick = () => manage("train", unit.id);
        field.append(train);
      }
      if (club.day < life.adult_at) {
        for (const sk of (
          {
            triangle: ["FiloEstocada", "FiloTorbellino"],
            square: ["PlacaFortaleza", "PlacaPulso"],
            circle: ["OrbeSingularidad", "OrbeTeleport"],
          } as Record<string, SkillType[]>
        )[unit.shape] || []) {
          if (life.learned.includes(sk)) continue;
          const learn = document.createElement("button");
          learn.textContent = `Entrenar ${sk.replace(/^(Filo|Placa|Orbe)/, "")} · #${unit.id}`;
          learn.disabled = life.training || life.learned.length >= 2;
          learn.style.minHeight = "44px";
          learn.onclick = () => manage("train", unit.id, null, sk);
          field.append(learn);
        }
      }
    }

    const valid = unit.life === "alive" && !unit.retired && !unit.locked && available(unit.id);
    const pairs: Record<string, [SkillType, SkillType]> = {
      triangle: ["FiloEstocada", "FiloTorbellino"],
      square: ["PlacaFortaleza", "PlacaPulso"],
      circle: ["OrbeSingularidad", "OrbeTeleport"],
    };
    const assigned = report.equipment_mode ? report.chips?.find((c) => c.entity_id === unit.id && !c.destroyed) : null;
    if (report.equipment_mode) {
      const current = document.createElement("p");
      current.textContent = assigned ? `${chipName(assigned.id)} · habilidad activa: ${skillShort(String(assigned.ability))}` : "Sin chip asignado";
      field.append(current);
      if (valid) {
        const chip = document.createElement("select");
        chip.setAttribute("aria-label", `Chip #${unit.id}`);
        for (const c of report.chips || []) {
          if (c.destroyed || c.class !== unit.shape || (c.entity_id !== null && c.entity_id !== unit.id)) continue;
          const option = document.createElement("option");
          option.value = c.id;
          option.textContent = `${chipName(c.id)} · ${shapeName(c.class)}`;
          chip.append(option);
        }
        if (assigned) chip.value = assigned.id;
        const ability = document.createElement("select");
        ability.setAttribute("aria-label", `Habilidad del chip #${unit.id}`);
        for (const sk of (pairs[unit.shape] || []).filter((sk) => !life || life.learned.includes(sk))) {
          const option = document.createElement("option");
          option.value = sk;
          option.textContent = skillDescriptions[sk];
          ability.append(option);
        }
        if (assigned?.ability) ability.value = assigned.ability;
        const save = document.createElement("button");
        save.textContent = `Asignar equipo #${unit.id}`;
        save.disabled = chip.options.length === 0 || ability.options.length === 0;
        save.onclick = () => void callbacks.onEquip(unit.id, chip.value, ability.value as SkillType);
        const remove = document.createElement("button");
        remove.textContent = `Quitar equipo #${unit.id}`;
        remove.disabled = !assigned;
        remove.onclick = () => void callbacks.onEquip(unit.id, null, null);
        const chipLabel = document.createElement("p");
        chipLabel.textContent = "Chip de clase:";
        const abilityLabel = document.createElement("p");
        abilityLabel.textContent = "Habilidad activa del chip (una por chip):";
        field.append(chipLabel);
        for (const e of [chip, ability, save, remove]) {
          if (e === ability) field.append(abilityLabel);
          Object.assign(e.style, {
            display: "block",
            maxWidth: "100%",
            width: "100%",
            minWidth: "0",
            boxSizing: "border-box",
            minHeight: "44px",
            marginBottom: "8px",
          });
          field.append(e);
        }
      }
    }

    if (!valid) {
      const p = document.createElement("p");
      p.textContent =
        unit.life !== "alive"
          ? "Muerto: no disponible"
          : unit.retired
            ? "Retirado: no disponible"
            : unit.locked
              ? "En encuentro: no disponible"
              : "No disponible por su etapa de vida o tarea actual";
      field.append(p);
    } else {
      const include = document.createElement("label");
      Object.assign(include.style, { display: "block", padding: "12px" });
      const check = document.createElement("input");
      check.type = "checkbox";
      check.disabled = !!report.equipment_mode && !assigned;
      check.checked = selected.has(String(unit.id));
      check.addEventListener("change", () => {
        if (check.checked) {
          const chosen = field.querySelector<HTMLInputElement>(`input[name="saved-${unit.id}"]:checked`);
          selected.set(String(unit.id), assigned?.ability || (chosen?.value as SkillType) || pairs[unit.shape][0]);
        } else {
          selected.delete(String(unit.id));
        }
        renderOrder();
      });
      include.append(check, document.createTextNode(" Incluir " + ({ triangle: "Filo", square: "Placa", circle: "Orbe" }[unit.shape] || unit.shape) + " nº " + unit.id + (check.disabled ? " (necesita un chip asignado)" : "")));
      field.append(include);

      for (const [which, skill] of pairs[unit.shape].entries()) {
        const label = document.createElement("label");
        Object.assign(label.style, { display: "block", padding: "12px" });
        const radio = document.createElement("input");
        radio.type = "radio";
        radio.name = "saved-" + unit.id;
        radio.value = skill;
        radio.disabled = !!report.equipment_mode;
        radio.checked = report.equipment_mode
          ? assigned?.ability === skill
          : selected.has(String(unit.id))
            ? selected.get(String(unit.id)) === skill
            : which === 0;
        radio.addEventListener("change", () => {
          check.checked = true;
          selected.set(String(unit.id), skill);
          renderOrder();
        });
        label.append(radio, document.createTextNode(" " + skillDescriptions[skill]));
        field.append(label);
      }
    }
    panel.append(field);
  }

  panel.append(orderPanel);
  if (club) {
    const save = document.createElement("button");
    save.type = "button";
    save.id = "club-save-lineup";
    save.textContent = "Guardar alineación";
    save.style.minHeight = "44px";
    save.onclick = () => {
      if (selected.size < 1 || selected.size > 3) return;
      void callbacks.onSaveLineup(
        club.day,
        order.map((individual_id) => ({ individual_id, ability: selected.get(individual_id)! })),
      );
    };
    orderPanel.before(save);
  }

  const status = document.createElement("p");
  status.setAttribute("role", "status");
  panel.append(status);

  if (callbacks.mode === "local_trial" && callbacks.onStartTrialJoin) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = "Confirmar selección y buscar rival";
    Object.assign(button.style, { minHeight: "48px", padding: "12px" });
    button.onclick = () => {
      if (selected.size < 1 || selected.size > 3) {
        status.textContent = "Elegí de uno a tres individuos vivos.";
        return;
      }
      callbacks.onStartTrialJoin!(
        order.map((individual_id) => ({ individual_id, ability: selected.get(individual_id)! })),
      );
      panel.remove();
    };
    panel.append(button);
  }

  if (isPortable && callbacks.onExitPortable) {
    const leave = document.createElement("button");
    leave.textContent = "Guardar y salir de Meow";
    leave.style.minHeight = "44px";
    const confirm = document.createElement("button");
    confirm.textContent = "Confirmar: rendir vivos y cerrar";
    confirm.style.minHeight = "44px";
    confirm.hidden = true;
    leave.onclick = () => {
      leave.hidden = true;
      confirm.hidden = false;
      callbacks.onExitPortable?.();
    };
    confirm.onclick = () => callbacks.onExitPortable?.();
    const warning = document.createElement("p");
    warning.textContent = "Salir durante el combate es rendirse. Solo conserva vivos; las bajas no vuelven.";
    warning.style.fontWeight = "bold";
    panel.append(warning, leave, confirm);
  }

  if (report.practice_available || isHosted) {
    const practice = document.createElement("button");
    practice.type = "button";
    practice.textContent = "Practicar con rival de prueba equipado";
    practice.dataset.clubPlay = "true";
    Object.assign(practice.style, {
      minHeight: "52px",
      padding: "14px",
      marginTop: "12px",
      background: isClubWorkspace ? "#245f47" : "",
      color: isClubWorkspace ? "white" : "",
      fontWeight: "bold",
      width: isClubWorkspace ? "100%" : "",
    });
    practice.onclick = () => {
      if (readyCount === 0) {
        status.textContent =
          livingCount === 0
            ? "Plantel agotado: no quedan individuos vivos disponibles. No hay reposición ni resurrección."
            : "No hay adultos equipados y disponibles para entrar en este día.";
        return;
      }
      if (selected.size < 1 || selected.size > 3) {
        status.textContent = "Elegí de uno a tres individuos equipados.";
        return;
      }
      practice.disabled = true;
      practice.textContent = "Preparando combate local…";
      status.textContent = "Preparando tu equipo y el rival automático. No se busca otro jugador.";
      const choices = order.map((individual_id) => ({
        individual_id,
        ability: selected.get(individual_id)!,
      }));
      void Promise.resolve(callbacks.onStartPractice(choices, club?.day ?? null)).catch((err: unknown) => {
        if (!practice.isConnected) return;
        practice.disabled = false;
        practice.textContent = practice.dataset.readyLabel || "Practicar con rival de prueba equipado";
        status.textContent =
          err instanceof Error
            ? err.message
            : "El combate no confirmó el inicio. No se reenvió automáticamente: recargá esta pestaña para consultar el estado.";
      });
      if (!isHosted) {
        window.setTimeout(() => {
          if (practice.isConnected && practice.disabled) {
            practice.disabled = false;
            practice.textContent = practice.dataset.readyLabel || "Practicar con rival de prueba equipado";
            status.textContent =
              "El combate no confirmó el inicio. No sigas esperando: recargá esta pestaña para consultar el estado. No cierres Meow ni borres datos.";
          }
        }, 8000);
      }
    };
    const practiceNote = document.createElement("p");
    practiceNote.textContent =
      "Rival local activo con su propio roster y chips de prueba. Ambos conservan bajas y pérdidas, sin reposición automática. No es PvP ni prueba de balance.";
    panel.append(practice, practiceNote);
    if (isHosted) {
      const free = document.createElement("button");
      free.type = "button";
      free.textContent = "Práctica (sin consecuencias)";
      free.dataset.clubFreePractice = "true";
      Object.assign(free.style, { minHeight: "52px", padding: "14px", marginTop: "8px", fontWeight: "bold", width: isClubWorkspace ? "100%" : "" });
      free.onclick = () => {
        if (readyCount === 0 || selected.size < 1 || selected.size > 3) {
          status.textContent = "Elegí de uno a tres individuos equipados.";
          return;
        }
        free.disabled = true;
        status.textContent = "Preparando práctica. No afecta tu progreso: sin muertes, chips, día, puntos ni habilidades.";
        const choices = order.map((individual_id) => ({ individual_id, ability: selected.get(individual_id)! }));
        void Promise.resolve(callbacks.onStartPractice(choices, club?.day ?? null, true)).catch((err: unknown) => {
          if (!free.isConnected) return;
          free.disabled = false;
          status.textContent = err instanceof Error ? err.message : "La práctica no confirmó el inicio. Recargá para consultar.";
        });
      };
      const freeNote = document.createElement("p");
      freeNote.textContent = "Práctica contra rival automático. No afecta tu progreso: no cambia tu plantel, ranking, día, chips ni habilidades. El resultado queda en el historial del encuentro.";
      panel.append(free, freeNote);
    }
  }

  if (isClubWorkspace) {
    arrangeClubWorkspace(panel, report, isHosted);
    if (isHosted) {
      panel.classList.add("hosted-club-workspace");
      const hostedStyle = document.createElement("style");
      hostedStyle.textContent = `
        #saved-trial-editor.club-workspace.hosted-club-workspace {
          inset: auto !important;
          max-height: none !important;
          overflow: visible !important;
          margin: 12px auto !important;
          width: calc(100% - 24px) !important;
        }
        @media (max-width: 600px) {
          #saved-trial-editor.club-workspace.hosted-club-workspace {
            inset: auto !important;
            max-height: none !important;
            margin: 6px auto !important;
            width: calc(100% - 12px) !important;
          }
        }
      `;
      panel.prepend(hostedStyle);
      const lineup = panel.querySelector("#club-lineup");
      const modeText = clubModeLabel(report);
      const playBtn = panel.querySelector<HTMLButtonElement>("[data-club-play]");
      if (playBtn && playBtn.textContent) {
        playBtn.textContent = `Jugar modo local contra BOT (${modeText}). No cuenta para el ranking`;
        playBtn.dataset.readyLabel = playBtn.textContent;
      }
      if (lineup && readyCount === 0) {
        const exhaustedBanner = document.createElement("p");
        exhaustedBanner.id = "club-exhausted-notice";
        exhaustedBanner.style.fontWeight = "700";
        exhaustedBanner.textContent =
          livingCount === 0
            ? "Plantel agotado: 0 individuos vivos. No se agregan reemplazos automáticos."
            : "Ningún adulto equipado disponible en este día de actividad. Usá Resolver entrenamiento y avanzar un día o asigná equipo.";
        lineup.prepend(exhaustedBanner);
      }
      if (lineup && callbacks.onReloadPage) {
        const reloadBtn = document.createElement("button");
        reloadBtn.type = "button";
        reloadBtn.id = "hosted-reload-roster";
        reloadBtn.textContent = "Consultar estado confirmado";
        reloadBtn.style.minHeight = "44px";
        reloadBtn.style.marginTop = "8px";
        reloadBtn.onclick = () => callbacks.onReloadPage!();
        lineup.append(reloadBtn);
      }
    }
    for (const id of [...openUnitIds, ...openSectionIds]) {
      const item = panel.querySelector<HTMLDetailsElement>(`#${id}`);
      if (item) item.open = true;
    }
  }

  renderOrder();
  containerParent.append(panel);
  panel.scrollTop = previousScroll;
  return panel;
}
