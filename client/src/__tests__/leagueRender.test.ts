import { describe, expect, it } from "vitest";
import fs from "node:fs";
import { renderClubPreparationPanel } from "../clubPreparationPanel";

describe("league table render", () => {
  it("shows tier, round, rank, bots and zones from the server table", () => {
    const table = JSON.parse(fs.readFileSync("/tmp/league-mid.json", "utf8"));
    const report: any = {
      player: "x", equipment_mode: true, practice_available: true, active_matches: 0, units: [], chips: [], 
      club: { day: 3, units: [], journal: [], competition: { mode: "league", division: 1, season: table.season, played: table.round, points: 0, wins: 0, losses: 0, cup_round: 0, cups: 0, opponent: "Atlas", table } },
    };
    const host = document.createElement("div");
    document.body.append(host);
    renderClubPreparationPanel(host, "c", report, { mode: "hosted_club" } as any);
    const t = document.getElementById("league-table");
    expect(t).not.toBeNull();
    expect((t as HTMLTableElement).rows.length).toBe(9);
    expect(document.body.textContent).toContain("(BOT)");expect(document.body.textContent).toContain("próximo rival: ");
    expect(document.body.textContent).toContain("no una competición compartida");
    fs.writeFileSync("/tmp/league-render.html", "<html><body style='background:#181b22;margin:0'>" + document.getElementById("saved-trial-editor")!.outerHTML + "</body></html>");
  });
});
