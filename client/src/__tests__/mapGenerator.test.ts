import { describe, it, expect } from "vitest";
import {
  MapGenerator,
  SeededRandom,
  TileType,
  createArenaMap,
  createRandomMap,
} from "../mapGenerator";

describe("SeededRandom", () => {
  it("should generate consistent values with same seed", () => {
    const rng1 = new SeededRandom(12345);
    const rng2 = new SeededRandom(12345);

    for (let i = 0; i < 10; i++) {
      expect(rng1.next()).toBe(rng2.next());
    }
  });

  it("should generate different values with different seeds", () => {
    const rng1 = new SeededRandom(12345);
    const rng2 = new SeededRandom(54321);

    expect(rng1.next()).not.toBe(rng2.next());
  });

  it("should generate integers within range", () => {
    const rng = new SeededRandom(42);
    for (let i = 0; i < 100; i++) {
      const value = rng.nextInt(5, 10);
      expect(value).toBeGreaterThanOrEqual(5);
      expect(value).toBeLessThanOrEqual(10);
    }
  });

  it("should generate booleans based on probability", () => {
    const rng = new SeededRandom(42);
    let trueCount = 0;
    for (let i = 0; i < 1000; i++) {
      if (rng.nextBool(0.3)) trueCount++;
    }
    expect(trueCount).toBeGreaterThan(200);
    expect(trueCount).toBeLessThan(400);
  });
});

describe("MapGenerator", () => {
  it("should create empty map with correct dimensions", () => {
    const generator = new MapGenerator({ width: 10, height: 8 });
    const tiles = generator.getTiles();

    expect(tiles.length).toBe(8);
    expect(tiles[0].length).toBe(10);
  });

  it("should generate arena map with border walls", () => {
    const tiles = createArenaMap(12, 10);

    expect(tiles[0][0]).toBe(TileType.Wall);
    expect(tiles[9][11]).toBe(TileType.Wall);

    let hasFloor = false;
    for (let y = 1; y < 9; y++) {
      for (let x = 1; x < 11; x++) {
        if (tiles[y][x] === TileType.Floor) {
          hasFloor = true;
          break;
        }
      }
    }
    expect(hasFloor).toBe(true);
  });

  it("should generate symmetric basic structure", () => {
    const tiles = createRandomMap(12, 10, 42);

    const halfWidth = Math.floor(12 / 2);
    for (let y = 0; y < 10; y++) {
      for (let x = 0; x < halfWidth; x++) {
        const isWallLeft = tiles[y][x] === TileType.Wall;
        const isWallRight = tiles[y][11 - x] === TileType.Wall;
        const isFloorLeft = tiles[y][x] === TileType.Floor;
        const isFloorRight = tiles[y][11 - x] === TileType.Floor;
        expect(isWallLeft).toBe(isWallRight);
        expect(isFloorLeft).toBe(isFloorRight);
      }
    }
  });

  it("should provide spawn points", () => {
    const generator = new MapGenerator({ width: 12, height: 10 });
    generator.generateSimpleRooms();
    const spawns = generator.getSpawnPoints();

    expect(spawns.player1.x).toBeLessThan(6);
    expect(spawns.player2.x).toBeGreaterThan(5);
    expect(spawns.player1.y).toBeGreaterThan(0);
    expect(spawns.player1.y).toBeLessThan(10);
  });

  it("should generate random map with BSP", () => {
    const generator = new MapGenerator({ width: 12, height: 10 });
    generator.generateBSP();
    const tiles = generator.getTiles();
    const rooms = generator.getRooms();

    expect(tiles.length).toBe(10);
    expect(tiles[0].length).toBe(12);
    expect(rooms.length).toBeGreaterThan(0);
  });

  it("should generate map with hazard tiles", () => {
    const tiles = createRandomMap(12, 10, 42);

    let hazardCount = 0;
    for (let y = 0; y < 10; y++) {
      for (let x = 0; x < 12; x++) {
        if (tiles[y][x] !== TileType.Floor && tiles[y][x] !== TileType.Wall) {
          hazardCount++;
        }
      }
    }
    expect(hazardCount).toBeGreaterThan(0);
  });

  it("should track rooms after generation", () => {
    const generator = new MapGenerator({
      width: 12,
      height: 10,
      roomAttempts: 5,
    });
    generator.generateSimpleRooms();
    const rooms = generator.getRooms();

    expect(Array.isArray(rooms)).toBe(true);
    rooms.forEach((room) => {
      expect(room.width).toBeGreaterThan(0);
      expect(room.height).toBeGreaterThan(0);
      expect(room.x).toBeGreaterThanOrEqual(0);
      expect(room.y).toBeGreaterThanOrEqual(0);
    });
  });

  it("should have all floor tiles connected", () => {
    const tiles = createArenaMap(10, 8);
    const visited = Array(8)
      .fill(null)
      .map(() => Array(10).fill(false));

    const findFirstFloor = (): { x: number; y: number } | null => {
      for (let y = 0; y < 8; y++) {
        for (let x = 0; x < 10; x++) {
          if (tiles[y][x] === TileType.Floor) {
            return { x, y };
          }
        }
      }
      return null;
    };

    const floodFill = (x: number, y: number): void => {
      if (
        x < 0 ||
        x >= 10 ||
        y < 0 ||
        y >= 8 ||
        visited[y][x] ||
        tiles[y][x] === TileType.Wall
      ) {
        return;
      }
      visited[y][x] = true;
      floodFill(x + 1, y);
      floodFill(x - 1, y);
      floodFill(x, y + 1);
      floodFill(x, y - 1);
    };

    const start = findFirstFloor();
    if (start) {
      floodFill(start.x, start.y);
    }

    let connectedFloors = 0;
    let totalFloors = 0;
    for (let y = 0; y < 8; y++) {
      for (let x = 0; x < 10; x++) {
        if (tiles[y][x] === TileType.Floor) {
          totalFloors++;
          if (visited[y][x]) {
            connectedFloors++;
          }
        }
      }
    }
    expect(connectedFloors).toBe(totalFloors);
  });
});

describe("TileType enum values", () => {
  it("should have correct values", () => {
    expect(TileType.Floor).toBe(0);
    expect(TileType.Wall).toBe(1);
    expect(TileType.Pit).toBe(2);
    expect(TileType.Water).toBe(3);
    expect(TileType.Fire).toBe(4);
    expect(TileType.Portal).toBe(5);
  });
});

describe("createRandomMap variations", () => {
  it("should generate different maps with different seeds", () => {
    const map1 = createRandomMap(10, 8, 100);
    const map2 = createRandomMap(10, 8, 200);

    let areEqual = true;
    for (let y = 0; y < 8 && areEqual; y++) {
      for (let x = 0; x < 10 && areEqual; x++) {
        if (map1[y][x] !== map2[y][x]) {
          areEqual = false;
        }
      }
    }
    expect(areEqual).toBe(false);
  });

  it("should generate same map with same seed", () => {
    const map1 = createRandomMap(10, 8, 42);
    const map2 = createRandomMap(10, 8, 42);

    let areEqual = true;
    for (let y = 0; y < 8 && areEqual; y++) {
      for (let x = 0; x < 10 && areEqual; x++) {
        if (map1[y][x] !== map2[y][x]) {
          areEqual = false;
        }
      }
    }
    expect(areEqual).toBe(true);
  });
});

