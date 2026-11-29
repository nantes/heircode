import { describe, expect, it } from "vitest";
import { renderClubPreparationPanel } from "../clubPreparationPanel";

function render(club: any, calls: any[]) {
  document.body.innerHTML = "";
  const report: any = { player: "x", equipment_mode: true, practice_available: true, active_matches: 0, units: [], chips: [], club };
  const host = document.createElement("div");
  document.body.append(host);
  renderClubPreparationPanel(host, "c", report, { mode: "hosted_club", onClubAction: (p: any) => { calls.push(p); } } as any);
  return [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Crear mi club")) as HTMLButtonElement | undefined;
}
describe("create club opt-in", () => {
  it("is offered without a club, asks first, sends create_club", () => {
    const calls: any[] = [];
    const b = render(undefined, calls)!;
    expect(b).toBeTruthy();
    (window as any).confirm = () => false; b.click(); expect(calls).toHaveLength(0);
    (window as any).confirm = () => true; b.click();
    expect(calls.map((c) => c.action)).toEqual(["create_club"]);
  });
  it("is not offered when a club exists", () => {
    expect(render({ day: 0, units: [], journal: [], competition: { mode: "league", division: 3, season: 1, played: 1, points: 0, wins: 0, losses: 1, cup_round: 0, cups: 0, opponent: null } }, [])).toBeUndefined();
  });
});
