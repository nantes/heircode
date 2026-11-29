import { describe, it, expect } from "vitest";
import { teamSynergies, synergyText } from "../synergy";
describe("team synergies (mirror of server)", () => {
  it("matches the server cases", () => {
    expect(teamSynergies([{shape:"triangle",x:0,y:0},{shape:"triangle",x:5,y:5},{shape:"triangle",x:9,y:9}])).toEqual({damage:15,defense:0,speed:0,ap:0});
    expect(teamSynergies([{shape:"square",x:0,y:0},{shape:"square",x:5,y:5},{shape:"square",x:9,y:9}])).toEqual({damage:0,defense:20,speed:0,ap:0});
    expect(teamSynergies([{shape:"triangle",x:0,y:0},{shape:"square",x:5,y:5},{shape:"circle",x:9,y:9}])).toEqual({damage:0,defense:10,speed:5,ap:0});
    expect(teamSynergies([{shape:"triangle",x:0,y:0},{shape:"triangle",x:1,y:0},{shape:"triangle",x:2,y:2}]).speed).toBe(2);
    expect(teamSynergies([{shape:"triangle",x:0,y:0},{shape:"triangle",x:1,y:1}]).speed).toBe(0);
  });
  it("shows only effective numbers, no recipes", () => {
    expect(synergyText({damage:0,defense:0,speed:0,ap:0})).toBe("");
    expect(synergyText({damage:15,defense:10,speed:5,ap:1})).toBe("Bonos de equipo en efecto: +15 potencia, -10% daño recibido, +5 velocidad, +1 AP");
  });
});
