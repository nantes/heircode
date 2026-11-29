import { describe, expect, it } from "vitest";
import { renderClubPreparationPanel } from "../clubPreparationPanel";

function render(competition: any, calls: any[] = []) {
  document.body.innerHTML = "";
  const report: any = { player: "x", equipment_mode: true, practice_available: true, active_matches: 0, units: [], chips: [], club: { day: 3, units: [], journal: [], competition } };
  const host = document.createElement("div");
  document.body.append(host);
  renderClubPreparationPanel(host, "c", report, { mode: "hosted_club", onClubAction: (p: any) => { calls.push(p); } } as any);
  return [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Pasar a la liga nueva")) as HTMLButtonElement | undefined;
}
const old = { mode: "league", division: 3, season: 1, played: 0, points: 0, wins: 0, losses: 0, cup_round: 0, cups: 0, opponent: null };

describe("offer to join the new league", () => {
  it("is offered to an old club between seasons and asks before acting", () => {
    const calls: any[] = [];
    const b = render(old, calls)!;
    expect(b).toBeTruthy();
    (window as any).confirm = () => false;
    b.click();
    expect(calls).toHaveLength(0);
    (window as any).confirm = () => true;
    b.click();
    expect(calls.map((c) => c.action)).toEqual(["join_league"]);
  });
  it("is not offered mid-season or to a club that already has a table", () => {
    expect(render({ ...old, played: 2, points: 4 })).toBeUndefined();
    const table = { tier: "B", season: 1, round: 0, rows: [], history: [], standing: [], next: "" };
    expect(render({ ...old, division: 2, table })).toBeUndefined();
  });
});
