export const TileType = {
  Floor: 0,
  Wall: 1,
  Pit: 2,
  Water: 3,
  Fire: 4,
  Portal: 5,
} as const;

export type TileTypeValue = (typeof TileType)[keyof typeof TileType];

export interface Point {
  x: number;
  y: number;
}

export interface Room {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface MapConfig {
  width: number;
  height: number;
  seed?: number;
  symmetric?: boolean;
  roomAttempts?: number;
  minRoomSize?: number;
  maxRoomSize?: number;
}

const DEFAULT_CONFIG: MapConfig = {
  width: 12,
  height: 10,
  symmetric: true,
  roomAttempts: 10,
  minRoomSize: 2,
  maxRoomSize: 4,
};

export class SeededRandom {
  private seed: number;

  constructor(seed: number) {
    this.seed = seed;
  }

  next(): number {
    this.seed = (this.seed * 1103515245 + 12345) & 0x7fffffff;
    return this.seed / 0x7fffffff;
  }

  nextInt(min: number, max: number): number {
    return Math.floor(this.next() * (max - min + 1)) + min;
  }

  nextBool(probability = 0.5): boolean {
    return this.next() < probability;
  }
}

export class MapGenerator {
  private width: number;
  private height: number;
  private rng: SeededRandom;
  private tiles: TileTypeValue[][];
  private rooms: Room[] = [];
  private symmetric: boolean;

  constructor(config: MapConfig = DEFAULT_CONFIG) {
    const finalConfig = { ...DEFAULT_CONFIG, ...config };
    this.width = finalConfig.width;
    this.height = finalConfig.height;
    this.symmetric = finalConfig.symmetric ?? true;
    this.rng = new SeededRandom(finalConfig.seed ?? Date.now());
    this.tiles = this.createEmptyMap();
  }

  private createEmptyMap(): TileTypeValue[][] {
    return Array(this.height)
      .fill(null)
      .map(() => Array(this.width).fill(TileType.Floor));
  }

  private roomsOverlap(x: number, y: number, w: number, h: number): boolean {
    const padding = 1;
    for (const room of this.rooms) {
      if (
        x < room.x + room.width + padding &&
        x + w + padding > room.x &&
        y < room.y + room.height + padding &&
        y + h + padding > room.y
      ) {
        return true;
      }
    }
    return false;
  }

  private addRoom(room: Room): void {
    this.rooms.push(room);
    for (let y = room.y; y < room.y + room.height; y++) {
      for (let x = room.x; x < room.x + room.width; x++) {
        this.tiles[y][x] = TileType.Floor;
      }
    }
  }

  private carveHorizontalCorridor(x1: number, x2: number, y: number): void {
    const minX = Math.min(x1, x2);
    const maxX = Math.max(x1, x2);
    for (let x = minX; x <= maxX; x++) {
      if (x >= 0 && x < this.width && y >= 0 && y < this.height) {
        this.tiles[y][x] = TileType.Floor;
      }
    }
  }

  private carveVerticalCorridor(y1: number, y2: number, x: number): void {
    const minY = Math.min(y1, y2);
    const maxY = Math.max(y1, y2);
    for (let y = minY; y <= maxY; y++) {
      if (x >= 0 && x < this.width && y >= 0 && y < this.height) {
        this.tiles[y][x] = TileType.Floor;
      }
    }
  }

  private connectRooms(room1: Room, room2: Room): void {
    const x1 = Math.floor(room1.x + room1.width / 2);
    const y1 = Math.floor(room1.y + room1.height / 2);
    const x2 = Math.floor(room2.x + room2.width / 2);
    const y2 = Math.floor(room2.y + room2.height / 2);

    if (this.rng.nextBool()) {
      this.carveHorizontalCorridor(x1, x2, y1);
      this.carveVerticalCorridor(y1, y2, x2);
    } else {
      this.carveVerticalCorridor(y1, y2, x1);
      this.carveHorizontalCorridor(x1, x2, y2);
    }
  }

  generateSimpleRooms(config?: MapConfig): TileTypeValue[][] {
    const finalConfig = { ...DEFAULT_CONFIG, ...config };
    this.width = finalConfig.width;
    this.height = finalConfig.height;
    this.symmetric = finalConfig.symmetric ?? true;
    this.tiles = this.createEmptyMap();
    this.rooms = [];

    const attempts = finalConfig.roomAttempts ?? 10;
    const minSize = finalConfig.minRoomSize ?? 2;
    const maxSize = finalConfig.maxRoomSize ?? 4;

    for (let i = 0; i < attempts; i++) {
      const w = this.rng.nextInt(minSize, maxSize);
      const h = this.rng.nextInt(minSize, maxSize);
      const x = this.rng.nextInt(1, this.width - w - 2);
      const y = this.rng.nextInt(1, this.height - h - 2);

      if (!this.roomsOverlap(x, y, w, h)) {
        this.addRoom({ x, y, width: w, height: h });
      }
    }

    for (let i = 1; i < this.rooms.length; i++) {
      this.connectRooms(this.rooms[i - 1], this.rooms[i]);
    }

    this.addBorder();
    this.addHazards();

    if (this.symmetric) {
      this.makeSymmetric();
    }

    return this.tiles;
  }

  generateBSP(config?: MapConfig): TileTypeValue[][] {
    const finalConfig = { ...DEFAULT_CONFIG, ...config };
    this.width = finalConfig.width;
    this.height = finalConfig.height;
    this.symmetric = finalConfig.symmetric ?? true;
    this.tiles = this.createEmptyMap();
    this.rooms = [];

    interface BSPNode {
      x: number;
      y: number;
      width: number;
      height: number;
      left?: BSPNode;
      right?: BSPNode;
      room?: Room;
    }

    const split = (node: BSPNode): void => {
      if (
        node.width <= 6 ||
        node.height <= 6 ||
        (node.width < 10 && node.height < 10 && this.rng.nextBool(0.3))
      ) {
        const roomW = this.rng.nextInt(2, Math.min(node.width - 2, 4));
        const roomH = this.rng.nextInt(2, Math.min(node.height - 2, 4));
        const roomX = node.x + this.rng.nextInt(1, node.width - roomW - 1);
        const roomY = node.y + this.rng.nextInt(1, node.height - roomH - 1);
        node.room = { x: roomX, y: roomY, width: roomW, height: roomH };
        return;
      }

      const splitHorizontally = this.rng.nextBool(
        node.width > node.height ? 0.6 : 0.4,
      );

      if (splitHorizontally) {
        const splitY = this.rng.nextInt(
          Math.floor(node.height * 0.3),
          Math.floor(node.height * 0.7),
        );
        node.left = {
          x: node.x,
          y: node.y,
          width: node.width,
          height: splitY,
        };
        node.right = {
          x: node.x,
          y: node.y + splitY,
          width: node.width,
          height: node.height - splitY,
        };
      } else {
        const splitX = this.rng.nextInt(
          Math.floor(node.width * 0.3),
          Math.floor(node.width * 0.7),
        );
        node.left = {
          x: node.x,
          y: node.y,
          width: splitX,
          height: node.height,
        };
        node.right = {
          x: node.x + splitX,
          y: node.y,
          width: node.width - splitX,
          height: node.height,
        };
      }

      split(node.left);
      split(node.right);
    };

    const collectRooms = (node: BSPNode): void => {
      if (node.room) {
        this.addRoom(node.room);
      }
      if (node.left) collectRooms(node.left);
      if (node.right) collectRooms(node.right);
    };

    const connectNodes = (node: BSPNode): void => {
      if (node.left && node.right && node.left.room && node.right.room) {
        this.connectRooms(node.left.room, node.right.room);
      }
      if (node.left) connectNodes(node.left);
      if (node.right) connectNodes(node.right);
    };

    const root: BSPNode = {
      x: 1,
      y: 1,
      width: this.width - 2,
      height: this.height - 2,
    };

    split(root);
    collectRooms(root);
    connectNodes(root);

    this.addBorder();
    this.addHazards();

    if (this.symmetric) {
      this.makeSymmetric();
    }

    return this.tiles;
  }

  private makeSymmetric(): void {
    const halfWidth = Math.floor(this.width / 2);
    for (let y = 0; y < this.height; y++) {
      for (let x = 0; x < halfWidth; x++) {
        this.tiles[y][x] = this.tiles[y][this.width - 1 - x];
      }
    }
  }

  private addBorder(): void {
    for (let x = 0; x < this.width; x++) {
      this.tiles[0][x] = TileType.Wall;
      this.tiles[this.height - 1][x] = TileType.Wall;
    }
    for (let y = 0; y < this.height; y++) {
      this.tiles[y][0] = TileType.Wall;
      this.tiles[y][this.width - 1] = TileType.Wall;
    }
  }

  private addHazards(): void {
    const hazardCount = Math.floor((this.width * this.height) / 30);
    for (let i = 0; i < hazardCount; i++) {
      const x = this.rng.nextInt(1, this.width - 2);
      const y = this.rng.nextInt(1, this.height - 2);
      if (this.tiles[y][x] === TileType.Floor) {
        const hazardRoll = this.rng.next();
        if (hazardRoll < 0.4) {
          this.tiles[y][x] = TileType.Water;
        } else if (hazardRoll < 0.6) {
          this.tiles[y][x] = TileType.Fire;
        } else if (hazardRoll < 0.75) {
          this.tiles[y][x] = TileType.Pit;
        } else if (hazardRoll < 0.85) {
          this.tiles[y][x] = TileType.Portal;
        }
      }
    }
  }

  getSpawnPoints(): { player1: Point; player2: Point } {
    const leftSpawn = { x: 2, y: Math.floor(this.height / 2) };
    const rightSpawn = {
      x: this.width - 3,
      y: Math.floor(this.height / 2),
    };

    if (this.symmetric) {
      return { player1: leftSpawn, player2: rightSpawn };
    }

    const p1 = {
      x: this.rng.nextInt(2, Math.floor(this.width / 3)),
      y: this.rng.nextInt(2, this.height - 2),
    };
    const p2 = {
      x: this.rng.nextInt(Math.floor((this.width * 2) / 3), this.width - 2),
      y: this.rng.nextInt(2, this.height - 2),
    };

    return { player1: p1, player2: p2 };
  }

  getRooms(): Room[] {
    return [...this.rooms];
  }

  getTiles(): TileTypeValue[][] {
    return this.tiles.map((row) => [...row]);
  }
}

export function createArenaMap(width = 12, height = 10): TileTypeValue[][] {
  const generator = new MapGenerator({ width, height, symmetric: true });
  return generator.generateSimpleRooms({
    width,
    height,
    symmetric: true,
    roomAttempts: 0,
  });
}

export function createRandomMap(
  width = 12,
  height = 10,
  seed?: number,
): TileTypeValue[][] {
  const generator = new MapGenerator({ width, height, seed, symmetric: true });
  return generator.generateBSP({ width, height, seed, symmetric: true });
}

