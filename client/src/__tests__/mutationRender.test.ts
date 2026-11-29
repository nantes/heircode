import { describe, expect, it } from "vitest";
import fs from "node:fs";
import { renderClubPreparationPanel } from "../clubPreparationPanel";

const unit = (id: number, extra: any = {}) => ({ id, shape: "triangle", combat_hp: 100, combat_ap: 4, generation: 2, parent_a_id: 1, parent_b_id: 2, life: "alive", retired: false, locked: false, ...extra });
const life = (id: number, extra: any = {}) => ({ id, born: 0, adult_at: 4, dies_at: 40, unavailable_until: 0, fatigue_until: 0, training: false, condition: 0, learned: [], formation: 0, ...extra });

describe("mutation visibility in the unit card", () => {
  it("shows the mutation of the carrier and nothing on a unit without one", () => {
    const report: any = {
      player: "x", equipment_mode: true, practice_available: true, active_matches: 0, chips: [],
      units: [unit(7), unit(8)],
      club: { day: 6, units: [life(7, { mutation: "AristasDeDiamante" }), life(8)], journal: [], competition: { mode: "league", division: 2, season: 1, played: 0, points: 0, wins: 0, losses: 0, cup_round: 0, cups: 0, opponent: "" } },
    };
    const host = document.createElement("div");
    document.body.append(host);
    renderClubPreparationPanel(host, "c", report, { mode: "hosted_club" } as any);
    const m = document.getElementById("unit-mutation-7");
    expect(m).not.toBeNull();
    expect(m!.textContent).toContain("Aristas de diamante");
    expect(document.getElementById("unit-mutation-8")).toBeNull();
    const card = m!.closest("details") ?? m!.parentElement!;
    if (process.env.MEOW_DUMP) fs.writeFileSync(process.env.MEOW_DUMP, "<html><body style='background:#181b22;color:#eee;font:16px sans-serif;margin:12px'>" + card.outerHTML + "</body></html>");
  });
  it("renders the Superconductor line, scoped to skills, in the real panel", () => {
    const report: any = {
      player: "x", equipment_mode: true, practice_available: true, active_matches: 0, chips: [],
      units: [unit(9, { mutation: "Superconductor" })],
      club: { day: 6, units: [life(9, { mutation: "Superconductor" })], journal: [], competition: { mode: "league", division: 2, season: 1, played: 0, points: 0, wins: 0, losses: 0, cup_round: 0, cups: 0, opponent: "" } },
    };
    const host = document.createElement("div");
    document.body.append(host);
    renderClubPreparationPanel(host, "c", report, { mode: "hosted_club" } as any);
    const m = document.getElementById("unit-mutation-9");
    expect(m).not.toBeNull();
    expect(m!.textContent).toContain("Superconductor");
    expect(m!.textContent).toContain("ante habilidades");
    const card = m!.closest("details") ?? m!.parentElement!;
    if (process.env.MEOW_DUMP2) fs.writeFileSync(process.env.MEOW_DUMP2, "<html><body style='background:#181b22;color:#eee;font:16px sans-serif;margin:12px;width:720px'>" + card.outerHTML + "</body></html>");
  });
});
