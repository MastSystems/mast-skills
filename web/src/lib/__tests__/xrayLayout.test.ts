import { describe, test, expect } from "vitest";
import { startXRayLayout } from "../xrayLayout";

describe("xrayLayout — domain anchors", () => {
  test("domain SimNodes are pinned in a hexagon at radius 340", async () => {
    const handle = startXRayLayout({
      specIds: ["lang-lexer"],
      componentIds: ["language/lexer"],
      edges: [{ from: "lang-lexer", to: "language/lexer", kind: "attaches" }],
      componentDomain: new Map([["language/lexer", "language"]]),
      specAttachedDomains: new Map([["lang-lexer", ["language"]]]),
      dominantDomain: new Map([["lang-lexer", "language"], ["language/lexer", "language"]]),
      activeKinds: new Set(["DependsOn", "Extends", "attaches", "Connects", "Cites", "References", "Targets"]),
    });
    for (let i = 0; i < 50; i++) handle.sim.tick();
    const language = handle.nodes.find(n => n.id === "@domain:language");
    expect(language).toBeTruthy();
    expect(language!.fx).not.toBeNull();
    expect(language!.fy).not.toBeNull();
    const r = Math.hypot(language!.fx!, language!.fy!);
    expect(r).toBeCloseTo(340, 0);
    handle.stop();
  });

  test("isolated component (degree 0) settles near its domain planet", () => {
    const handle = startXRayLayout({
      specIds: [],
      componentIds: ["language/lexer"],
      edges: [],
      componentDomain: new Map([["language/lexer", "language"]]),
      specAttachedDomains: new Map(),
      dominantDomain: new Map([["language/lexer", "language"]]),
      activeKinds: new Set(["DependsOn", "Extends", "attaches", "Connects", "Cites", "References", "Targets"]),
    });
    for (let i = 0; i < 200; i++) handle.sim.tick();
    const planet = handle.nodes.find(n => n.id === "@domain:language")!;
    const comp = handle.nodes.find(n => n.id === "language/lexer")!;
    const dist = Math.hypot((comp.x ?? 0) - planet.fx!, (comp.y ?? 0) - planet.fy!);
    expect(dist).toBeLessThan(200);
    expect(comp.degree).toBe(0);
    handle.stop();
  });

  test("high-degree node settles closer to center than low-degree node", () => {
    const handle = startXRayLayout({
      specIds: ["s1", "s2", "s3", "s4", "s5"],
      componentIds: ["c1"],
      edges: [
        { from: "c1", to: "s1", kind: "attaches" },
        { from: "c1", to: "s2", kind: "DependsOn" },
        { from: "c1", to: "s3", kind: "DependsOn" },
        { from: "c1", to: "s4", kind: "References" },
        { from: "c1", to: "s5", kind: "References" },
      ],
      componentDomain: new Map([["c1", "lang"]]),
      specAttachedDomains: new Map([["s1", ["lang"]]]),
      dominantDomain: new Map([
        ["c1", "lang"], ["s1", "lang"], ["s2", "lang"],
        ["s3", "lang"], ["s4", "lang"], ["s5", "lang"],
      ]),
      activeKinds: new Set(["DependsOn", "Extends", "attaches", "Connects", "Cites", "References", "Targets"]),
    });
    for (let i = 0; i < 200; i++) handle.sim.tick();
    const comp = handle.nodes.find(n => n.id === "c1")!;
    const spec = handle.nodes.find(n => n.id === "s5")!;
    const compR = Math.hypot(comp.x ?? 0, comp.y ?? 0);
    const specR = Math.hypot(spec.x ?? 0, spec.y ?? 0);
    expect(comp.degree).toBeGreaterThan(spec.degree);
    expect(compR).toBeLessThan(specR);
    handle.stop();
  });
});
