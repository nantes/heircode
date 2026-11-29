import { describe, expect, it } from "vitest";
import fs from "node:fs";
import { renderClubPreparationPanel } from "../clubPreparationPanel";

describe("table right after a closed season (engine state)", () => {
  it("shows the new tier, the reset round and the history entry", () => {
    const { table, text } = JSON.parse(fs.readFileSync("/tmp/league-closed.json", "utf8"));
    const report: any = {
      player: "x", equipment_mode: true, practice_available: true, active_matches: 0, units: [], chips: [],
      club: { day: 9, units: [], journal: [], competition: { mode: "league", division: 1, season: table.season, played: 0, points: 0, wins: 0, losses: 0, cup_round: 0, cups: 0, opponent: null, table } },
    };
    const host = document.createElement("div");
    document.body.append(host);
    renderClubPreparationPanel(host, "c", report, { mode: "hosted_club" } as any);
    const body = document.body.textContent || "";
    expect(body).toContain("Liga A");
    expect(body).toContain("jornadas jugadas 0/7");
    expect(body).toContain("T1 Liga B 2º Ascenso");
    expect(body).toContain("Zona de descenso");
    expect(text).toContain("Ascenso");
    fs.writeFileSync("/tmp/league-closed.html", "<html><body style='margin:0'>" + document.getElementById("saved-trial-editor")!.outerHTML + "</body></html>");
  });
});
