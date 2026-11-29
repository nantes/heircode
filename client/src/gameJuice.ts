import Phaser from "phaser";

export const ShakeIntensity = {
  LIGHT: 0.005,
  MEDIUM: 0.01,
  HEAVY: 0.02,
  CRITICAL: 0.03,
} as const;

export const HitstopFrames = {
  LIGHT: 2,
  HEAVY: 4,
  SKILL: 6,
  CRITICAL: 8,
} as const;

export const ComboMilestones = [3, 5, 10, 25, 50] as const;

export function getHitstopMs(frames: number): number {
  return (frames / 60) * 1000;
}

export function getComboMultiplier(combo: number): number {
  if (combo >= 25) return 1.5;
  if (combo >= 10) return 1.25;
  if (combo >= 5) return 1.1;
  return 1.0;
}

export function getRandomOffset(range: number = 20): number {
  return Math.random() * range - range / 2;
}

export class GameJuice {
  private scene: Phaser.Scene;

  constructor(scene: Phaser.Scene) {
    this.scene = scene;
  }

  screenShake(
    intensity: number = ShakeIntensity.MEDIUM,
    duration: number = 100,
  ): void {
    this.scene.cameras.main.shake(duration, intensity);
  }

  screenFlash(
    color: number = 0xffffff,
    duration: number = 50,
    alpha: number = 0.3,
  ): void {
    this.scene.cameras.main.flash(duration, color, alpha);
  }

  hitstop(frames: number, scale: number = 1): Promise<void> {
    return new Promise((resolve) => {
      this.scene.time.timeScale = 0;
      const ms = getHitstopMs(frames * scale);
      this.scene.time.delayedCall(ms, () => {
        this.scene.time.timeScale = 1;
        resolve();
      });
    });
  }

  damagePopup(
    x: number,
    y: number,
    damage: number,
    isCritical: boolean = false,
  ): void {
    const text = `${damage}`;
    const fontSize = isCritical ? "32px" : "24px";
    const color = isCritical ? "#ffff00" : "#ffffff";
    const scale = isCritical ? 1.5 : 1;

    const popup = this.scene.add.text(x + getRandomOffset(), y, text, {
      fontSize,
      color,
      stroke: "#000000",
      strokeThickness: 3,
      fontFamily: "Arial Black",
    });
    popup.setOrigin(0.5);
    popup.setScale(scale);

    this.scene.tweens.add({
      targets: popup,
      alpha: 0,
      y: y - 50,
      duration: 800,
      ease: "Power2",
      onComplete: () => popup.destroy(),
    });
  }

  comboPopup(x: number, y: number, combo: number): void {
    if (combo < 2) return;

    const isMilestone = ComboMilestones.includes(
      combo as (typeof ComboMilestones)[number],
    );
    const fontSize = isMilestone ? "36px" : "28px";
    const color = isMilestone ? "#ff00ff" : "#00ffff";

    const popup = this.scene.add.text(x, y, `${combo} COMBO!`, {
      fontSize,
      color,
      stroke: "#000000",
      strokeThickness: 4,
      fontFamily: "Arial Black",
    });
    popup.setOrigin(0.5);

    if (isMilestone) {
      popup.setScale(1.5);
      this.scene.tweens.add({
        targets: popup,
        scale: 1,
        duration: 200,
        ease: "Back.easeOut",
      });
    }

    this.scene.tweens.add({
      targets: popup,
      alpha: 0,
      y: y - 80,
      duration: 1000,
      ease: "Power2",
      onComplete: () => popup.destroy(),
    });
  }

  hitSpark(x: number, y: number, count: number = 5): void {
    for (let i = 0; i < count; i++) {
      const spark = this.scene.add.circle(
        x,
        y,
        Phaser.Math.Between(2, 5),
        0xffffff,
      );

      const angle = (Math.PI * 2 * i) / count + Math.random() * 0.5;
      const distance = Phaser.Math.Between(20, 40);

      this.scene.tweens.add({
        targets: spark,
        x: x + Math.cos(angle) * distance,
        y: y + Math.sin(angle) * distance,
        alpha: 0,
        scale: 0,
        duration: 200,
        ease: "Power2",
        onComplete: () => spark.destroy(),
      });
    }
  }

  deathExplosion(x: number, y: number): void {
    const particleCount = 30;
    const colors = [0xff0000, 0xff6600, 0xffff00];

    for (let i = 0; i < particleCount; i++) {
      const color = colors[Phaser.Math.Between(0, colors.length - 1)];
      const particle = this.scene.add.circle(
        x,
        y,
        Phaser.Math.Between(3, 8),
        color,
      );

      const angle = Math.random() * Math.PI * 2;
      const distance = Phaser.Math.Between(30, 80);

      this.scene.tweens.add({
        targets: particle,
        x: x + Math.cos(angle) * distance,
        y: y + Math.sin(angle) * distance,
        alpha: 0,
        scale: 0,
        duration: 500,
        ease: "Power2",
        onComplete: () => particle.destroy(),
      });
    }

    this.screenShake(ShakeIntensity.HEAVY, 150);
    this.screenFlash(0xff0000, 100, 0.5);
  }

  skillEffect(x: number, y: number, color: number = 0x00ffff): void {
    const ring = this.scene.add.circle(x, y, 20, color, 0.6);

    this.scene.tweens.add({
      targets: ring,
      scale: 3,
      alpha: 0,
      duration: 400,
      ease: "Power2",
      onComplete: () => ring.destroy(),
    });

    for (let i = 0; i < 8; i++) {
      const particle = this.scene.add.circle(x, y, 4, color);
      const angle = (Math.PI * 2 * i) / 8;

      this.scene.tweens.add({
        targets: particle,
        x: x + Math.cos(angle) * 60,
        y: y + Math.sin(angle) * 60,
        alpha: 0,
        duration: 300,
        ease: "Power2",
        onComplete: () => particle.destroy(),
      });
    }
  }
}

