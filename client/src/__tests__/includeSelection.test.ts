import { describe, expect, it } from "vitest";
import { renderClubPreparationPanel } from "../clubPreparationPanel";

const life = (id: number, adult_at: number) => ({ id, born: adult_at - 4, adult_at, dies_at: adult_at + 36, unavailable_until: 0, fatigue_until: 0, training: false, condition: 2, learned: [], formation: 2 });
function report(): any {
  const ids = [7, 8, 9, 92, 93, 97];
  return {
    player: "x", equipment_mode: true, practice_available: true, active_matches: 0,
    units: ids.map((id) => ({ id, shape: ["triangle", "square", "circle"][id % 3], life: "alive", combat_hp: 110, combat_ap: 4, power_percent: 100, move_range: 1, retired: false, locked: false })),
    chips: ids.map((id) => ({ id: "c" + id, class: ["triangle", "square", "circle"][id % 3], destroyed: false, entity_id: id, ability: { triangle: "FiloEstocada", square: "PlacaFortaleza", circle: "OrbeSingularidad" }[["triangle", "square", "circle"][id % 3] as "triangle"] })),
    club: { day: 28, deployment: [], saved_lineup: null, units: ids.map((id) => life(id, id === 97 ? 24 : 0)), journal: [], competition: { mode: "league", division: 2, season: 1, played: 3, points: 0, wins: 0, losses: 3, cup_round: 0, cups: 0, opponent: null } },
  };
}
describe("lineup selection by include checkbox", () => {
  it("selecting #97, #92 and #93 by their own labels saves exactly those three, and lists every checkbox", () => {
    sessionStorage.clear();
    document.body.innerHTML = "";
    const host = document.createElement("div"); document.body.append(host);
    const saved: any[] = [];
    renderClubPreparationPanel(host, "c-incl", report(), { mode: "hosted_club", onClubAction: async () => {}, onSaveLineup: async (_d: number, ch: any) => { saved.push(ch); } } as any);
    const boxes = [...document.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    const labels = boxes.map((b) => (b.closest("label")?.textContent || "(no label)").trim().slice(0, 40));
    console.log("CHECKBOXES", JSON.stringify(labels));
    const byLabel = (id: number) => boxes.find((b) => (b.closest("label")?.textContent || "").includes("Incluir #" + id + "") && !(b.closest("label")?.textContent || "").includes("Incluir #" + id + "0"))!;
    for (const id of [97, 92, 93]) { const b = byLabel(id); expect(b, "checkbox for #" + id).toBeTruthy(); b.click(); }
    const save = document.getElementById("club-save-lineup") as HTMLButtonElement;
    save.click();
    console.log("SAVED", JSON.stringify(saved));
    expect(saved.length).toBe(1);
    expect(saved[0].map((c: any) => c.individual_id).sort()).toEqual(["92", "93", "97"]);
  });
});
