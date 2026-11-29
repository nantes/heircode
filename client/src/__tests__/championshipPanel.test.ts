import fs from "node:fs";
import { describe, expect, it } from "vitest";
import { renderClubPreparationPanel } from "../clubPreparationPanel";

const e = (name: string, tier: string) => ({ name, tier });
const tie = (a: any, b: any, winner: string | null = null) => ({ a, b, winner });
function report(champ: any, mode = "league"): any {
  return {
    player: "x", equipment_mode: true, practice_available: true, active_matches: 0, units: [], chips: [],
    club: { day: 9, units: [], journal: [], competition: { mode, division: 1, season: 2, played: 0, points: 0, wins: 0, losses: 0, cup_round: 0, cups: 0, opponent: null, championship: champ } },
  };
}
function render(r: any, calls: any[] = []) {
  document.body.innerHTML = "";
  const host = document.createElement("div");
  document.body.append(host);
  renderClubPreparationPanel(host, "c", r, { mode: "hosted_club", onClubAction: async (p: any) => { calls.push(p); } } as any);
  return document.getElementById("club-championship");
}
describe("championship bracket", () => {
  const round0 = [tie(e("Tu club", "B"), e("Cometa", "A")), tie(e("Atlas", "B"), e("Delta", "A")), tie(e("Faro", "A"), e("Zona Sur", "B")), tie(e("Gamma", "A"), e("Ribera", "B"))];
  it("shows the bracket and a button only while the player has a pending tie", () => {
    const calls: any[] = [];
    const box = render(report({ season: 1, round: 0, rounds: [round0], champion: null }), calls)!;
    expect(box.textContent).toContain("Tu club (Liga B) vs Cometa (Liga A)");
    const btn = [...box.querySelectorAll("button")].find((b) => b.textContent!.includes("Campeonato: Cuartos"))!;
    expect(btn).toBeTruthy();
    fs.writeFileSync("/tmp/champ-panel.html", "<html><body style='margin:12px;font-family:sans-serif;width:720px'>" + box.outerHTML.replace("<details", "<details open") + "</body></html>");
    btn.click();
    expect(JSON.stringify(calls)).toContain("championship");
  });
  it("tells the player when eliminated and shows the champion at the end", () => {
    const lost = round0.map((t, i) => ({ ...t, winner: i === 0 ? "Cometa" : t.a.name }));
    const out = render(report({ season: 1, round: 1, rounds: [lost, [tie(e("Cometa", "A"), e("Atlas", "B"))]], champion: null }))!;
    expect(out.textContent).toContain("Tu club no está en esta ronda");
    expect([...out.querySelectorAll("button")].length).toBe(0);
    const done = render(report({ season: 1, round: 2, rounds: [lost, [tie(e("Cometa", "A"), e("Atlas", "B"), "Cometa")], [tie(e("Cometa", "A"), e("Faro", "A"), "Cometa")]], champion: "Cometa" }))!;
    expect(done.textContent).toContain("campeón Cometa");
    expect([...done.querySelectorAll("button")].length).toBe(0);
  });
  it("renders nothing for clubs without a championship", () => {
    expect(render(report(undefined))).toBeNull();
  });
});
