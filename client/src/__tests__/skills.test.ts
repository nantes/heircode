import { describe, it, expect } from "vitest";
import {
  ShapeType,
  SkillType,
  SKILLS,
  canUseSkill,
  getSkillRange,
  getSkillAPCost,
  type SkillInfo,
} from "../skills";

describe("Skills Module", () => {
  describe("SKILLS constant", () => {
    it("should have skills for all shapes", () => {
      expect(SKILLS[ShapeType.Triangle]).toBeDefined();
      expect(SKILLS[ShapeType.Square]).toBeDefined();
      expect(SKILLS[ShapeType.Circle]).toBeDefined();
    });

    it("should have Q and E skills for each shape", () => {
      expect(SKILLS[ShapeType.Triangle].q).toBeDefined();
      expect(SKILLS[ShapeType.Triangle].e).toBeDefined();
      expect(SKILLS[ShapeType.Square].q).toBeDefined();
      expect(SKILLS[ShapeType.Square].e).toBeDefined();
      expect(SKILLS[ShapeType.Circle].q).toBeDefined();
      expect(SKILLS[ShapeType.Circle].e).toBeDefined();
    });

    it("should have passives for each shape", () => {
      expect(SKILLS[ShapeType.Triangle].passive).toBeTruthy();
      expect(SKILLS[ShapeType.Square].passive).toBeTruthy();
      expect(SKILLS[ShapeType.Circle].passive).toBeTruthy();
    });

    it("should have correct key bindings", () => {
      expect(SKILLS[ShapeType.Triangle].q.key).toBe("Q");
      expect(SKILLS[ShapeType.Triangle].e.key).toBe("E");
      expect(SKILLS[ShapeType.Square].q.key).toBe("Q");
      expect(SKILLS[ShapeType.Square].e.key).toBe("E");
      expect(SKILLS[ShapeType.Circle].q.key).toBe("Q");
      expect(SKILLS[ShapeType.Circle].e.key).toBe("E");
    });
  });

  describe("FILO (Triangle) skills", () => {
    it("Estocada should have correct stats", () => {
      const skill = SKILLS[ShapeType.Triangle].q;
      expect(skill.apCost).toBe(2);
      expect(skill.range).toBe(1);
      expect(skill.cooldown).toBe(2);
      expect(skill.type).toBe(SkillType.FiloEstocada);
    });

    it("Torbellino should have correct stats", () => {
      const skill = SKILLS[ShapeType.Triangle].e;
      expect(skill.apCost).toBe(3);
      expect(skill.range).toBe(1);
      expect(skill.cooldown).toBe(3);
      expect(skill.type).toBe(SkillType.FiloTorbellino);
    });
  });

  describe("PLACA (Square) skills", () => {
    it("Fortaleza should have correct stats", () => {
      const skill = SKILLS[ShapeType.Square].q;
      expect(skill.apCost).toBe(2);
      expect(skill.range).toBe(0);
      expect(skill.cooldown).toBe(3);
      expect(skill.type).toBe(SkillType.PlacaFortaleza);
    });

    it("Pulso should have correct stats", () => {
      const skill = SKILLS[ShapeType.Square].e;
      expect(skill.apCost).toBe(3);
      expect(skill.range).toBe(2);
      expect(skill.cooldown).toBe(3);
      expect(skill.type).toBe(SkillType.PlacaPulso);
    });
  });

  describe("ORBE (Circle) skills", () => {
    it("Singularidad should have correct stats", () => {
      const skill = SKILLS[ShapeType.Circle].q;
      expect(skill.apCost).toBe(3);
      expect(skill.range).toBe(3);
      expect(skill.cooldown).toBe(4);
      expect(skill.type).toBe(SkillType.OrbeSingularidad);
    });

    it("Teleport should have correct stats", () => {
      const skill = SKILLS[ShapeType.Circle].e;
      expect(skill.apCost).toBe(2);
      expect(skill.range).toBe(4);
      expect(skill.cooldown).toBe(3);
      expect(skill.type).toBe(SkillType.OrbeTeleport);
    });
  });

  describe("canUseSkill", () => {
    it("should return true when enough AP and no cooldown", () => {
      const skill: SkillInfo = {
        type: SkillType.FiloEstocada,
        name: "Estocada",
        apCost: 2,
        range: 1,
        cooldown: 2,
        description: "Test",
        key: "Q",
      };
      expect(canUseSkill(4, skill, 0)).toBe(true);
    });

    it("should return false when not enough AP", () => {
      const skill: SkillInfo = {
        type: SkillType.FiloEstocada,
        name: "Estocada",
        apCost: 2,
        range: 1,
        cooldown: 2,
        description: "Test",
        key: "Q",
      };
      expect(canUseSkill(1, skill, 0)).toBe(false);
    });

    it("should return false when on cooldown", () => {
      const skill: SkillInfo = {
        type: SkillType.FiloEstocada,
        name: "Estocada",
        apCost: 2,
        range: 1,
        cooldown: 2,
        description: "Test",
        key: "Q",
      };
      expect(canUseSkill(4, skill, 1)).toBe(false);
    });
  });

  describe("getSkillRange", () => {
    it("should return correct range for each skill type", () => {
      expect(getSkillRange(SkillType.FiloEstocada)).toBe(1);
      expect(getSkillRange(SkillType.FiloTorbellino)).toBe(1);
      expect(getSkillRange(SkillType.PlacaFortaleza)).toBe(0);
      expect(getSkillRange(SkillType.PlacaPulso)).toBe(2);
      expect(getSkillRange(SkillType.OrbeSingularidad)).toBe(3);
      expect(getSkillRange(SkillType.OrbeTeleport)).toBe(4);
    });
  });

  describe("getSkillAPCost", () => {
    it("should return correct AP cost for each skill type", () => {
      expect(getSkillAPCost(SkillType.FiloEstocada)).toBe(2);
      expect(getSkillAPCost(SkillType.FiloTorbellino)).toBe(3);
      expect(getSkillAPCost(SkillType.PlacaFortaleza)).toBe(2);
      expect(getSkillAPCost(SkillType.PlacaPulso)).toBe(3);
      expect(getSkillAPCost(SkillType.OrbeSingularidad)).toBe(3);
      expect(getSkillAPCost(SkillType.OrbeTeleport)).toBe(2);
    });
  });
});

