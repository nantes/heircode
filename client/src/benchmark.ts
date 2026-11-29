export interface BenchmarkResult {
  name: string;
  iterations: number;
  totalTimeMs: number;
  avgTimeNs: number;
  opsPerSec: number;
}

export class Benchmark {
  private results: BenchmarkResult[] = [];

  run(name: string, iterations: number, fn: () => void): BenchmarkResult {
    const start = performance.now();
    for (let i = 0; i < iterations; i++) {
      fn();
    }
    const end = performance.now();
    const totalTimeMs = end - start;
    const avgTimeNs = (totalTimeMs * 1_000_000) / iterations;
    const opsPerSec = iterations / (totalTimeMs / 1000);

    const result: BenchmarkResult = {
      name,
      iterations,
      totalTimeMs,
      avgTimeNs,
      opsPerSec,
    };
    this.results.push(result);
    return result;
  }

  printSummary(): void {
    console.log("\n=== Performance Benchmark Results ===");
    console.log(
      "%-30s | %10s | %12s | %12s | %12s",
      "Benchmark",
      "Iterations",
      "Total (ms)",
      "μs/op",
      "ops/s",
    );
    console.log("-".repeat(85));

    for (const r of this.results) {
      console.log(
        "%-30s | %10d | %12.3f | %12.3f | %12.0f",
        r.name,
        r.iterations,
        r.totalTimeMs,
        r.avgTimeNs / 1000,
        r.opsPerSec,
      );
    }
    console.log("=".repeat(85));
  }

  getResults(): BenchmarkResult[] {
    return [...this.results];
  }

  clear(): void {
    this.results = [];
  }
}

export function runMapGeneratorBenchmarks(): void {
  const benchmark = new Benchmark();
  const {
    MapGenerator,
    createArenaMap,
    createRandomMap,
  } = require("./mapGenerator");

  benchmark.run("createArenaMap (12x10)", 1000, () => {
    createArenaMap(12, 10);
  });

  benchmark.run("createRandomMap BSP (12x10)", 500, () => {
    createRandomMap(12, 10, Date.now());
  });

  benchmark.run("MapGenerator constructor", 10000, () => {
    new MapGenerator({ width: 12, height: 10 });
  });

  benchmark.run("generateSimpleRooms", 1000, () => {
    const gen = new MapGenerator({ width: 12, height: 10 });
    gen.generateSimpleRooms();
  });

  benchmark.run("generateBSP", 500, () => {
    const gen = new MapGenerator({ width: 12, height: 10 });
    gen.generateBSP();
  });

  benchmark.run("getSpawnPoints", 10000, () => {
    const gen = new MapGenerator({ width: 12, height: 10 });
    gen.generateSimpleRooms();
    gen.getSpawnPoints();
  });

  benchmark.printSummary();
}

export function runSynergyBenchmarks(): void {
  const benchmark = new Benchmark();

  const entities = [
    {
      id: "e1",
      x: 3,
      y: 3,
      currentHp: 100,
      active: true,
      shapeType: "triangle" as const,
    },
    {
      id: "e2",
      x: 4,
      y: 3,
      currentHp: 100,
      active: true,
      shapeType: "triangle" as const,
    },
    {
      id: "e3",
      x: 5,
      y: 3,
      currentHp: 100,
      active: true,
      shapeType: "triangle" as const,
    },
  ];

  benchmark.run("Filter alive units", 100000, () => {
    entities.filter((e) => e.currentHp > 0 && e.active);
  });

  benchmark.run("Count shapes", 100000, () => {
    entities.filter((e) => e.shapeType === "triangle").length;
  });

  benchmark.run("Adjacency check", 100000, () => {
    const e1 = entities[0];
    const e2 = entities[1];
    const dx = Math.abs(e1.x - e2.x);
    const dy = Math.abs(e1.y - e2.y);
    dx <= 1 && dy <= 1 && dx + dy <= 1;
  });

  benchmark.run("Manhattan distance", 100000, () => {
    const e1 = entities[0];
    const e2 = entities[2];
    Math.abs(e1.x - e2.x) + Math.abs(e1.y - e2.y);
  });

  benchmark.run("Synergy calculation (simple)", 50000, () => {
    const shapes = entities
      .filter((u) => u.currentHp > 0)
      .map((u) => u.shapeType);

    const triangleCount = shapes.filter((s) => s === "triangle").length;

    let damage = 0;
    if (triangleCount >= 3) damage += 15;
  });

  benchmark.printSummary();
}

export function runArrayBenchmarks(): void {
  const benchmark = new Benchmark();

  const testArray = Array.from({ length: 100 }, (_, i) => ({
    id: i,
    value: i * 2,
  }));

  benchmark.run("Array.filter", 50000, () => {
    testArray.filter((x) => x.value > 50);
  });

  benchmark.run("Array.map", 50000, () => {
    testArray.map((x) => x.value * 2);
  });

  benchmark.run("Array.reduce", 50000, () => {
    testArray.reduce((acc, x) => acc + x.value, 0);
  });

  benchmark.run("Array.find", 50000, () => {
    testArray.find((x) => x.id === 50);
  });

  benchmark.run("Array.includes", 50000, () => {
    testArray.some((x) => x.id === 50);
  });

  benchmark.run("forEach loop", 50000, () => {
    let sum = 0;
    testArray.forEach((x) => {
      sum += x.value;
    });
  });

  benchmark.run("for loop", 50000, () => {
    let sum = 0;
    for (let i = 0; i < testArray.length; i++) {
      sum += testArray[i].value;
    }
  });

  benchmark.run("for-of loop", 50000, () => {
    let sum = 0;
    for (const x of testArray) {
      sum += x.value;
    }
  });

  benchmark.printSummary();
}

export function runMathBenchmarks(): void {
  const benchmark = new Benchmark();

  benchmark.run("Math.abs", 1000000, () => {
    Math.abs(-42);
  });

  benchmark.run("Math.floor", 1000000, () => {
    Math.floor(42.9);
  });

  benchmark.run("Math.random", 100000, () => {
    Math.random();
  });

  benchmark.run("Math.sqrt", 1000000, () => {
    Math.sqrt(42);
  });

  benchmark.run("Math.pow(2, 10)", 1000000, () => {
    Math.pow(2, 10);
  });

  benchmark.run("Number.toFixed", 100000, () => {
    (42.123456).toFixed(2);
  });

  benchmark.run("String template", 100000, () => {
    const x = 42;
    `value: ${x}`;
  });

  benchmark.run("String concat", 100000, () => {
    const x = 42;
    "value: " + x;
  });

  benchmark.printSummary();
}

export function runObjectBenchmarks(): void {
  const benchmark = new Benchmark();

  benchmark.run("Object.create", 100000, () => {
    Object.create(null);
  });

  benchmark.run("Object.keys", 100000, () => {
    const obj = { a: 1, b: 2, c: 3 };
    Object.keys(obj);
  });

  benchmark.run("Object.values", 100000, () => {
    const obj = { a: 1, b: 2, c: 3 };
    Object.values(obj);
  });

  benchmark.run("Object spread", 50000, () => {
    const obj = { a: 1, b: 2 };
    ({ ...obj, c: 3 });
  });

  benchmark.run("JSON.stringify", 50000, () => {
    const obj = { a: 1, b: 2, c: 3, d: [1, 2, 3] };
    JSON.stringify(obj);
  });

  benchmark.run("JSON.parse", 50000, () => {
    const str = '{"a":1,"b":2,"c":3,"d":[1,2,3]}';
    JSON.parse(str);
  });

  benchmark.printSummary();
}

export function runAllBenchmarks(): void {
  console.log("\n" + "=".repeat(50));
  console.log("POLÍGONO Client Performance Benchmarks");
  console.log("=".repeat(50));

  runMathBenchmarks();
  runArrayBenchmarks();
  runObjectBenchmarks();
  runSynergyBenchmarks();

  console.log("\nBenchmarks complete!");
}

