import { describe, test, expect } from "vitest";
import {
  inspectorId,
  dimId,
  nodeClickAction,
  isDragClick,
  escapeAction,
  DRAG_SUPPRESS_THRESHOLD_PX,
} from "../xrayInteraction";

describe("inspectorId — hover wins, focus is fallback", () => {
  test("returns null when neither is set", () => {
    expect(inspectorId(null, null)).toBeNull();
  });
  test("returns the hovered id when only hover is set", () => {
    expect(inspectorId("h", null)).toBe("h");
  });
  test("returns the focused id when only focus is set", () => {
    expect(inspectorId(null, "f")).toBe("f");
  });
  test("hover preempts focus so the user can scan neighbors while focused", () => {
    expect(inspectorId("h", "f")).toBe("h");
  });
});

describe("dimId — focus wins, hover is fallback", () => {
  test("returns null when neither is set", () => {
    expect(dimId(null, null)).toBeNull();
  });
  test("returns the hovered id when only hover is set", () => {
    expect(dimId("h", null)).toBe("h");
  });
  test("returns the focused id when only focus is set", () => {
    expect(dimId(null, "f")).toBe("f");
  });
  test("focus anchors the dim even while hovering, so the visual context stays stable", () => {
    expect(dimId("h", "f")).toBe("f");
  });
});

describe("nodeClickAction", () => {
  test("clicking an unfocused node focuses on it (spec)", () => {
    expect(
      nodeClickAction({ clickedId: "a", focusedId: null, kind: "spec" }),
    ).toEqual({ kind: "focus", id: "a" });
  });
  test("clicking an unfocused node focuses on it (component)", () => {
    expect(
      nodeClickAction({ clickedId: "a", focusedId: null, kind: "component", domain: "d" }),
    ).toEqual({ kind: "focus", id: "a" });
  });
  test("clicking a different node while one is focused refocuses on the clicked one", () => {
    expect(
      nodeClickAction({ clickedId: "a", focusedId: "b", kind: "spec" }),
    ).toEqual({ kind: "focus", id: "a" });
  });
  test("clicking the focused spec node navigates to its detail page", () => {
    expect(
      nodeClickAction({ clickedId: "a", focusedId: "a", kind: "spec" }),
    ).toEqual({ kind: "navigate-spec", id: "a" });
  });
  test("clicking the focused component node navigates to its domain", () => {
    expect(
      nodeClickAction({ clickedId: "c", focusedId: "c", kind: "component", domain: "core" }),
    ).toEqual({ kind: "navigate-domain", domain: "core" });
  });
  test("clicking a focused component with no known domain is a no-op", () => {
    expect(
      nodeClickAction({ clickedId: "c", focusedId: "c", kind: "component" }),
    ).toBeNull();
  });
});

describe("isDragClick", () => {
  test("a pointerup at the exact same coords is not a drag", () => {
    expect(isDragClick(100, 100, 100, 100)).toBe(false);
  });
  test("a tiny jitter under the threshold is not a drag (mouse settling on click)", () => {
    expect(isDragClick(100, 100, 102, 101)).toBe(false);
  });
  test("movement equal to the threshold is not a drag (strict greater-than)", () => {
    // exactly 3px diagonal: hypot(3,0) = 3, NOT > 3
    expect(isDragClick(100, 100, 103, 100)).toBe(false);
  });
  test("movement past the threshold counts as a drag", () => {
    expect(isDragClick(100, 100, 105, 100)).toBe(true);
  });
  test("threshold is configurable", () => {
    expect(isDragClick(0, 0, 7, 0, 5)).toBe(true);
    expect(isDragClick(0, 0, 4, 0, 5)).toBe(false);
  });
  test("default threshold matches the constant export", () => {
    const justOver = DRAG_SUPPRESS_THRESHOLD_PX + 0.5;
    expect(isDragClick(0, 0, justOver, 0)).toBe(true);
  });
});

describe("escapeAction", () => {
  test("noop when neither hover nor focus is set", () => {
    expect(escapeAction(null, null)).toBe("noop");
  });
  test("clears hover when only hover is set", () => {
    expect(escapeAction("h", null)).toBe("clear-hover");
  });
  test("clears focus when only focus is set", () => {
    expect(escapeAction(null, "f")).toBe("clear-focus");
  });
  test("focus is cleared first even when both are set", () => {
    expect(escapeAction("h", "f")).toBe("clear-focus");
  });
});
