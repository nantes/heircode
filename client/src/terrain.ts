import Phaser from "phaser";

export type TerrainType =
  | "floor"
  | "wall"
  | "pit"
  | "water"
  | "fire"
  | "portal";

export const TERRAIN_COLORS: Record<TerrainType, number> = {
  floor: 0x222222,
  wall: 0x666666,
  pit: 0x000000,
  water: 0x0066ff,
  fire: 0xff4400,
  portal: 0xff00ff,
};

export function canMoveTo(terrain: TerrainType): boolean {
  return terrain === "floor" || terrain === "portal";
}

export function movementCost(terrain: TerrainType): number {
  switch (terrain) {
    case "floor":
    case "portal":
      return 1;
    case "water":
    case "fire":
      return 2;
    default:
      return Infinity;
  }
}

export function dealsHazardDamage(terrain: TerrainType): boolean {
  return terrain === "water" || terrain === "fire";
}

export function getHazardDamage(terrain: TerrainType): number {
  switch (terrain) {
    case "water":
      return 5;
    case "fire":
      return 10;
    default:
      return 0;
  }
}

export class TerrainRenderer {
  private scene: Phaser.Scene;
  private terrainLayer: Phaser.GameObjects.Container;
  private hazardParticles: Map<string, Phaser.GameObjects.Graphics> = new Map();

  constructor(scene: Phaser.Scene) {
    this.scene = scene;
    this.terrainLayer = scene.add.container(0, 0);
  }

  renderTerrain(
    map: TerrainType[][],
    gridSize: number,
    walls: Map<string, { hp: number; maxHp: number }>,
  ): void {
    this.terrainLayer.removeAll(true);

    for (let x = 0; x < map.length; x++) {
      for (let y = 0; y < map[x].length; y++) {
        const terrain = map[x][y];
        const px = x * gridSize;
        const py = y * gridSize;

        this.renderTile(terrain, px, py, gridSize);

        if (terrain === "wall") {
          const key = `${x},${y}`;
          const wall = walls.get(key);
          if (wall) {
            this.renderWallHp(px, py, gridSize, wall.hp, wall.maxHp);
          }
        }
      }
    }
  }

  private renderTile(
    terrain: TerrainType,
    x: number,
    y: number,
    gridSize: number,
  ): void {
    const color = TERRAIN_COLORS[terrain];
    const graphics = this.scene.add.graphics();

    switch (terrain) {
      case "floor":
        graphics.fillStyle(color, 0.3);
        graphics.fillRect(x, y, gridSize, gridSize);
        graphics.lineStyle(1, 0x333333, 0.5);
        graphics.strokeRect(x, y, gridSize, gridSize);
        break;

      case "wall":
        graphics.fillStyle(color, 1);
        graphics.fillRect(x + 4, y + 4, gridSize - 8, gridSize - 8);
        graphics.lineStyle(2, 0xaaaaaa, 1);
        graphics.strokeRect(x + 4, y + 4, gridSize - 8, gridSize - 8);
        break;

      case "pit":
        graphics.fillStyle(color, 1);
        graphics.fillRect(x, y, gridSize, gridSize);
        graphics.lineStyle(2, 0xff0000, 0.5);
        graphics.strokeRect(x + 2, y + 2, gridSize - 4, gridSize - 4);
        break;

      case "water":
        graphics.fillStyle(color, 0.6);
        graphics.fillRect(x, y, gridSize, gridSize);
        this.addWaterAnimation(x, y, gridSize);
        break;

      case "fire":
        graphics.fillStyle(color, 0.4);
        graphics.fillRect(x, y, gridSize, gridSize);
        this.addFireAnimation(x, y, gridSize);
        break;

      case "portal":
        graphics.fillStyle(color, 0.5);
        graphics.fillCircle(x + gridSize / 2, y + gridSize / 2, gridSize / 3);
        this.addPortalAnimation(x, y, gridSize);
        break;
    }

    this.terrainLayer.add(graphics);
  }

  private renderWallHp(
    x: number,
    y: number,
    gridSize: number,
    hp: number,
    maxHp: number,
  ): void {
    const barWidth = gridSize - 8;
    const barHeight = 4;
    const barX = x + 4;
    const barY = y + gridSize - 8;
    const fillPercent = hp / maxHp;

    const graphics = this.scene.add.graphics();
    graphics.fillStyle(0x333333, 1);
    graphics.fillRect(barX, barY, barWidth, barHeight);

    const hpColor =
      fillPercent > 0.5 ? 0x00ff00 : fillPercent > 0.25 ? 0xffff00 : 0xff0000;
    graphics.fillStyle(hpColor, 1);
    graphics.fillRect(barX, barY, barWidth * fillPercent, barHeight);

    this.terrainLayer.add(graphics);
  }

  private addFireAnimation(x: number, y: number, gridSize: number): void {
    const key = `fire_${x}_${y}`;
    if (this.hazardParticles.has(key)) return;

    const particles = this.scene.add.graphics();
    let frame = 0;

    this.scene.time.addEvent({
      delay: 100,
      callback: () => {
        particles.clear();
        frame = (frame + 1) % 4;
        for (let i = 0; i < 3; i++) {
          const fx = (frame + i) % 4;
          const px = x + gridSize / 2 + (fx - 1.5) * 4;
          const py = y + gridSize / 2 - fx * 3 + i * 4;
          const size = 4 - i;
          particles.fillStyle(0xff6600, 0.9 - i * 0.2);
          particles.fillCircle(px, py, size);
        }
      },
      loop: true,
    });

    this.hazardParticles.set(key, particles);
    this.terrainLayer.add(particles);
  }

  private addWaterAnimation(x: number, y: number, gridSize: number): void {
    const key = `water_${x}_${y}`;
    if (this.hazardParticles.has(key)) return;

    const wave = this.scene.add.graphics();
    let phase = 0;

    this.scene.time.addEvent({
      delay: 50,
      callback: () => {
        wave.clear();
        phase += 0.2;
        for (let i = 0; i < 4; i++) {
          const wy = y + (i / 4) * gridSize + Math.sin(phase + i) * 4;
          wave.lineStyle(2, 0x00aaff, 0.6);
          wave.beginPath();
          wave.moveTo(x, wy);
          wave.lineTo(x + gridSize, wy);
          wave.strokePath();
        }
      },
      loop: true,
    });

    this.hazardParticles.set(key, wave);
    this.terrainLayer.add(wave);
  }

  private addPortalAnimation(x: number, y: number, gridSize: number): void {
    const key = `portal_${x}_${y}`;
    if (this.hazardParticles.has(key)) return;

    const ring = this.scene.add.graphics();
    let scale = 0.5;

    this.scene.time.addEvent({
      delay: 50,
      callback: () => {
        ring.clear();
        scale += 0.05;
        if (scale > 1.5) scale = 0.5;
        ring.lineStyle(3, 0xff00ff, 1.5 - scale);
        ring.strokeCircle(
          x + gridSize / 2,
          y + gridSize / 2,
          (gridSize / 3) * scale,
        );
      },
      loop: true,
    });

    this.hazardParticles.set(key, ring);
    this.terrainLayer.add(ring);
  }

  destroy(): void {
    this.hazardParticles.forEach((p) => p.destroy());
    this.hazardParticles.clear();
    this.terrainLayer.destroy(true);
  }
}

