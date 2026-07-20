import { describe, test, expect } from "vitest";

describe("vitest smoke", () => {
  test("can run a test", () => {
    expect(1 + 1).toBe(2);
  });
});
