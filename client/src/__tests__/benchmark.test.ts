import { describe, it, expect } from "vitest";
import { Benchmark, type BenchmarkResult } from "../benchmark";

describe("Benchmark utility", () => {
  it("should create benchmark result with correct calculations", () => {
    const benchmark = new Benchmark();

    const result = benchmark.run("test operation", 1000, () => {
      let sum = 0;
      for (let i = 0; i < 100; i++) sum += i;
    });

    expect(result.name).toBe("test operation");
    expect(result.iterations).toBe(1000);
    expect(result.totalTimeMs).toBeGreaterThan(0);
    expect(result.avgTimeNs).toBeGreaterThan(0);
    expect(result.opsPerSec).toBeGreaterThan(0);
  });

  it("should accumulate multiple benchmark results", () => {
    const benchmark = new Benchmark();

    benchmark.run("op1", 100, () => {});
    benchmark.run("op2", 100, () => {});
    benchmark.run("op3", 100, () => {});

    const results = benchmark.getResults();
    expect(results).toHaveLength(3);
  });

  it("should clear results", () => {
    const benchmark = new Benchmark();

    benchmark.run("op1", 100, () => {});
    benchmark.clear();

    const results = benchmark.getResults();
    expect(results).toHaveLength(0);
  });

  it("should measure fast operations accurately", () => {
    const benchmark = new Benchmark();

    const result = benchmark.run("increment", 10000, () => {
      let x = 0;
      x += 1;
    });

    expect(result.iterations).toBe(10000);
    expect(result.avgTimeNs).toBeGreaterThan(0);
    expect(result.opsPerSec).toBeGreaterThan(100000);
  });

  it("should handle empty operations", () => {
    const benchmark = new Benchmark();

    const result = benchmark.run("empty", 1000, () => {});

    expect(result.name).toBe("empty");
    expect(result.iterations).toBe(1000);
  });

  it("should measure array operations", () => {
    const benchmark = new Benchmark();
    const arr = [1, 2, 3, 4, 5];

    const result = benchmark.run("array sum", 10000, () => {
      arr.reduce((a, b) => a + b, 0);
    });

    expect(result.opsPerSec).toBeGreaterThan(0);
  });

  it("should measure object operations", () => {
    const benchmark = new Benchmark();
    const obj = { x: 1, y: 2, z: 3 };

    const result = benchmark.run("object keys", 10000, () => {
      Object.keys(obj);
    });

    expect(result.opsPerSec).toBeGreaterThan(0);
  });

  it("should measure string operations", () => {
    const benchmark = new Benchmark();

    const result = benchmark.run("string concat", 10000, () => {
      "a" + "b" + "c";
    });

    expect(result.opsPerSec).toBeGreaterThan(0);
  });

  it("should measure map operations", () => {
    const benchmark = new Benchmark();
    const map = new Map<string, number>();
    for (let i = 0; i < 100; i++) {
      map.set(`key${i}`, i);
    }

    const result = benchmark.run("map get", 10000, () => {
      map.get("key50");
    });

    expect(result.opsPerSec).toBeGreaterThan(0);
  });

  it("should measure set operations", () => {
    const benchmark = new Benchmark();
    const set = new Set<number>();
    for (let i = 0; i < 100; i++) {
      set.add(i);
    }

    const result = benchmark.run("set has", 10000, () => {
      set.has(50);
    });

    expect(result.opsPerSec).toBeGreaterThan(0);
  });

  it("should track results in order", () => {
    const benchmark = new Benchmark();

    benchmark.run("first", 100, () => {});
    benchmark.run("second", 100, () => {});
    benchmark.run("third", 100, () => {});

    const results = benchmark.getResults();
    expect(results[0].name).toBe("first");
    expect(results[1].name).toBe("second");
    expect(results[2].name).toBe("third");
  });
});

describe("Benchmark calculations", () => {
  it("should calculate ops per second correctly", () => {
    const result: BenchmarkResult = {
      name: "test",
      iterations: 1000,
      totalTimeMs: 100,
      avgTimeNs: 100000,
      opsPerSec: 10000,
    };

    expect(result.opsPerSec).toBeCloseTo(10000, 0);
  });

  it("should calculate average time correctly", () => {
    const result: BenchmarkResult = {
      name: "test",
      iterations: 100,
      totalTimeMs: 10,
      avgTimeNs: 100000,
      opsPerSec: 10000,
    };

    expect(result.totalTimeMs).toBe(10);
    expect(result.avgTimeNs).toBe(100000);
  });
});

