import { describe, test, expect } from "vitest";
import { hullPathForDomain, hullCentroid } from "../hulls";

describe("hullPathForDomain", () => {
  test("single point produces a circle path", () => {
    const path = hullPathForDomain([{ x: 0, y: 0 }]);
    expect(path).toMatch(/^M/);
    expect(path.length).toBeGreaterThan(0);
  });
  test("two points produce a stadium path", () => {
    const path = hullPathForDomain([{ x: 0, y: 0 }, { x: 100, y: 0 }]);
    expect(path).toMatch(/^M/);
  });
  test("three or more points produce a closed path", () => {
    const path = hullPathForDomain([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 50, y: 100 },
    ]);
    expect(path).toMatch(/Z\s*$/);
  });
  test("empty input returns empty string", () => {
    expect(hullPathForDomain([])).toBe("");
  });
});

describe("hullCentroid", () => {
  test("centroid of equilateral triangle is the mean point", () => {
    const c = hullCentroid([{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 5, y: 10 }]);
    expect(c.x).toBeCloseTo(5, 5);
    expect(c.y).toBeCloseTo(10 / 3, 5);
  });
});
