import { renderClubPreparationPanel, type ClubReportPayload, type TrialChoice } from "./clubPreparationPanel";
import type { SkillType } from "./messages";

export function randomRequestId(): string {
  const bytes = new Uint8Array(16);
  if (typeof crypto !== "undefined" && crypto.getRandomValues) {
    crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < bytes.length; i++) bytes[i] = Math.floor(Math.random() * 256);
  }
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

async function parseError(response: Response, fallback: string): Promise<string> {
  try {
    const body: unknown = await response.json();
    if (body && typeof body === "object" && "error" in body && typeof body.error === "string") {
      return body.error;
    }
  } catch {}
  return fallback;
}

export async function fetchHostedRoster(playerId: string): Promise<ClubReportPayload> {
  const response = await fetch("/me/roster", {
    credentials: "same-origin",
    cache: "no-store",
    signal: AbortSignal.timeout(10_000),
  });
  if (!response.ok) {
    throw new Error(
      response.status === 401
        ? "Sesión vencida o inválida. Volvé a iniciar acceso."
        : "No se pudo consultar tu plantel guardado.",
    );
  }
  const report: ClubReportPayload = await response.json();
  if (report.player !== playerId || report.error || !Array.isArray(report.units)) {
    throw new Error(report.error || "El servidor no confirmó un plantel válido.");
  }
  return report;
}

async function postJson<T>(url: string, payload: unknown, fallbackError: string): Promise<T> {
  const response = await fetch(url, {
    method: "POST",
    credentials: "same-origin",
    cache: "no-store",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  if (!response.ok) {
    throw new Error(await parseError(response, fallbackError));
  }
  return (await response.json()) as T;
}

export function postHostedEquipment(
  entityId: number,
  chipId: string | null,
  ability: SkillType | null,
): Promise<ClubReportPayload> {
  return postJson<ClubReportPayload>(
    "/me/equipment",
    { entity_id: entityId, chip_id: chipId, ability },
    "No se pudo cambiar el equipo.",
  );
}

export function postHostedClubAction(payload: {
  expected_day: number;
  action: string;
  first: number | null;
  second: number | null;
  ability: SkillType | null;
  deployment_order?: number[];
}): Promise<ClubReportPayload> {
  return postJson<ClubReportPayload>(
    "/me/club/action",
    payload,
    "No se pudo confirmar el cambio del plantel.",
  );
}

export function postHostedLineup(expectedDay: number, choices: TrialChoice[]): Promise<ClubReportPayload> {
  return postJson<ClubReportPayload>(
    "/me/lineup",
    { expected_day: expectedDay, choices },
    "No se pudo guardar la alineación.",
  );
}

export interface HostedEncounterStartResponse {
  state: "created" | "idempotent_ready" | "other_instance" | "conflict" | "invalid" | "unavailable";
  match_id?: string;
  opponent_name?: string;
  error?: string;
}

/** Never retries automatically on network failure or uncertain outcome. */
export async function postHostedStartPractice(
  expectedDay: number | null,
  choices: TrialChoice[],
  requestId: string = randomRequestId(),
  freePractice = false,
): Promise<{ matchId: string }> {
  const response = await fetch("/me/encounters/practice", {
    method: "POST",
    credentials: "same-origin",
    cache: "no-store",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      expected_day: expectedDay,
      choices,
      request_id: requestId,
      ...(freePractice ? { free_practice: true } : {}),
    }),
    signal: AbortSignal.timeout(10_000),
  });
  if (!response.ok) {
    const fallback =
      response.status === 409
        ? "Ya existe un encuentro activo o una solicitud previa. Recargá para consultar el estado confirmado."
        : response.status === 401
          ? "Tu sesión expiró. Recargá para volver a validar."
          : "No se confirmó la creación del encuentro. No se reenvió automáticamente: recargá para consultar.";
    throw new Error(await parseError(response, fallback));
  }
  const body = (await response.json()) as HostedEncounterStartResponse;
  if (!body.match_id || (body.state !== "created" && body.state !== "idempotent_ready")) {
    throw new Error(body.error || "El servidor no confirmó la partida.");
  }
  return { matchId: body.match_id };
}

export async function mountHostedPreparation(
  root: HTMLElement,
  playerId: string,
  onMatchCreated: (matchId: string) => void,
): Promise<void> {
  let busy = false;
  const applyReport = (next: ClubReportPayload) => {
    renderClubPreparationPanel(root, playerId, next, {
      mode: "hosted_club",
      onInspect: async () => {
        if (busy) return;
        busy = true;
        try {
          const fresh = await fetchHostedRoster(playerId);
          applyReport(fresh);
        } finally {
          busy = false;
        }
      },
      onEquip: async (entityId, chipId, ability) => {
        if (busy) return;
        busy = true;
        try {
          const updated = await postHostedEquipment(entityId, chipId, ability);
          applyReport(updated);
        } catch (err) {
          applyReport({
            ...next,
            equipment_error: err instanceof Error ? err.message : "No se confirmó el equipo.",
          });
        } finally {
          busy = false;
        }
      },
      onClubAction: async (payload) => {
        if (busy) return;
        busy = true;
        try {
          const updated = await postHostedClubAction(payload);
          applyReport(updated);
        } catch (err) {
          applyReport({
            ...next,
            equipment_error: err instanceof Error ? err.message : "No se confirmó la acción del club.",
          });
        } finally {
          busy = false;
        }
      },
      onSaveLineup: async (expectedDay, choices) => {
        if (busy) return;
        busy = true;
        try {
          const updated = await postHostedLineup(expectedDay, choices);
          applyReport(updated);
        } catch (err) {
          applyReport({
            ...next,
            equipment_error: err instanceof Error ? err.message : "No se guardó la alineación.",
          });
        } finally {
          busy = false;
        }
      },
      onStartPractice: async (choices, expectedDay, freePractice) => {
        if (busy) throw new Error("Operación en curso. Esperá confirmación o recargá.");
        busy = true;
        try {
          const started = await postHostedStartPractice(expectedDay, choices, undefined, freePractice === true);
          onMatchCreated(started.matchId);
        } finally {
          busy = false;
        }
      },
      onReloadPage: () => location.reload(),
    });
  };

  root.textContent = "Consultando tu plantel guardado…";
  const initial = await fetchHostedRoster(playerId);
  root.textContent = "";
  applyReport(initial);
}
