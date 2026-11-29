import { afterEach, describe, expect, it, vi } from "vitest";
import {
  fetchHostedRoster,
  mountHostedPreparation,
  postHostedClubAction,
  postHostedEquipment,
  postHostedLineup,
  postHostedStartPractice,
  randomRequestId,
} from "../hostedPreparation";
import type { GameMessage } from "../messages";

type Report = Extract<GameMessage, { type: "LabReport" }>["payload"];

function sampleReport(alive = true): Report {
  return {
    player: "owner_a",
    equipment_mode: true,
    practice_available: true,
    active_matches: 0,
    units: [
      {
        id: 11,
        shape: "triangle",
        life: alive ? "alive" : "dead",
        combat_hp: 100,
        combat_ap: 4,
        power_percent: 100,
        move_range: 1,
        retired: false,
        locked: false,
      },
    ],
    chips: [
      {
        id: "owner_a_chip_1",
        class: "triangle",
        destroyed: false,
        entity_id: alive ? 11 : null,
        ability: alive ? "FiloEstocada" : null,
      },
    ],
    club: {
      day: 2,
      deployment: [11],
      friendly_walls: false,
      saved_lineup: [{ individual_id: "11", ability: "FiloEstocada" }],
      units: [
        {
          id: 11,
          born: -4,
          adult_at: 0,
          dies_at: 36,
          unavailable_until: 0,
          fatigue_until: 0,
          training: false,
          condition: 0,
          learned: ["FiloEstocada", "FiloTorbellino"],
          formation: 2,
        },
      ],
      journal: ["Día 2: prueba"],
      competition: {
        mode: "friendly",
        division: 3,
        season: 1,
        played: 0,
        points: 0,
        wins: 0,
        losses: 0,
        cup_round: 0,
        cups: 0,
        opponent: "local_bot",
      },
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("hosted preparation HTTP client", () => {
  it("uses same-origin no-store cookies and verifies report owner", async () => {
    const fetcher = vi.fn().mockResolvedValue({
      ok: true,
      json: async () => sampleReport(),
    });
    vi.stubGlobal("fetch", fetcher);

    const report = await fetchHostedRoster("owner_a");
    expect(report.player).toBe("owner_a");
    expect(fetcher.mock.calls[0][0]).toBe("/me/roster");
    expect(fetcher.mock.calls[0][1]).toMatchObject({
      credentials: "same-origin",
      cache: "no-store",
    });

    await expect(fetchHostedRoster("owner_b")).rejects.toThrow();
  });

  it("sends equipment, club actions, lineup, and encounter start via POST JSON without auto-retry", async () => {
    const fetcher = vi
      .fn()
      .mockResolvedValueOnce({ ok: true, json: async () => sampleReport() })
      .mockResolvedValueOnce({ ok: true, json: async () => sampleReport() })
      .mockResolvedValueOnce({ ok: true, json: async () => sampleReport() })
      .mockResolvedValueOnce({
        ok: true,
        status: 201,
        json: async () => ({ state: "created", match_id: "lab_123", opponent_name: "Bot" }),
      })
      .mockRejectedValueOnce(new Error("network drop"));
    vi.stubGlobal("fetch", fetcher);

    await postHostedEquipment(11, "owner_a_chip_1", "FiloTorbellino");
    expect(fetcher.mock.calls[0][0]).toBe("/me/equipment");
    expect(fetcher.mock.calls[0][1]).toMatchObject({ method: "POST", credentials: "same-origin", cache: "no-store" });

    await postHostedClubAction({
      expected_day: 2,
      action: "league",
      first: null,
      second: null,
      ability: null,
    });
    expect(fetcher.mock.calls[1][0]).toBe("/me/club/action");

    await postHostedLineup(2, [{ individual_id: "11", ability: "FiloEstocada" }]);
    expect(fetcher.mock.calls[2][0]).toBe("/me/lineup");

    const reqId = randomRequestId();
    expect(reqId).toMatch(/^[0-9a-f]{32}$/);
    const created = await postHostedStartPractice(
      2,
      [{ individual_id: "11", ability: "FiloEstocada" }],
      reqId,
    );
    expect(created.matchId).toBe("lab_123");
    expect(fetcher.mock.calls[3][0]).toBe("/me/encounters/practice");

    // Uncertain network drop fails immediately without automatic replay.
    await expect(
      postHostedStartPractice(2, [{ individual_id: "11", ability: "FiloEstocada" }], reqId),
    ).rejects.toThrow("network drop");
    expect(fetcher).toHaveBeenCalledTimes(5);
  });

  it("explains exhausted roster state clearly and disables play without replenishment", async () => {
    const exhausted = sampleReport(false);
    const fetcher = vi.fn().mockResolvedValue({
      ok: true,
      json: async () => exhausted,
    });
    vi.stubGlobal("fetch", fetcher);

    const root = document.createElement("div");
    document.body.append(root);
    await mountHostedPreparation(root, "owner_a", vi.fn());

    const play = document.querySelector<HTMLButtonElement>("[data-club-play]")!;
    expect(play).not.toBeNull();
    expect(play.disabled).toBe(true);
    expect(document.getElementById("club-exhausted-notice")?.textContent).toContain("Plantel agotado");
    expect(document.querySelector('[role="status"]')?.textContent).toContain("No hay reposición");
  });
});
