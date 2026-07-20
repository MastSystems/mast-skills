import { describe, test, expect } from "vitest";
import { computeDominantDomain } from "../dominantDomain";
import type { EdgeKind } from "@/domain";

describe("computeDominantDomain", () => {
  test("components keep their declared domain (authoritative)", () => {
    const out = computeDominantDomain({
      specs: [],
      components: [{ id: "lexer", domain: "language" }, { id: "linker", domain: "lint" }],
      edges: [],
    });
    expect(out.get("lexer")).toBe("language");
    expect(out.get("linker")).toBe("lint");
  });

  test("declared attaches form the prior (single-attached spec lands in its declared domain)", () => {
    const out = computeDominantDomain({
      specs: [{ id: "lang-lexer", attached: ["language"] }],
      components: [{ id: "lexer", domain: "language" }],
      edges: [{ from: "lang-lexer", to: "lexer", kind: "attaches" as EdgeKind }],
    });
    expect(out.get("lang-lexer")).toBe("language");
  });

  test("multi-attached spec with strong edges into one cluster lands there", () => {
    const out = computeDominantDomain({
      specs: [{ id: "ci-gates", attached: ["cli", "lint"] }],
      components: [
        { id: "clap",     domain: "cli" },
        { id: "per-file", domain: "lint" },
        { id: "linker",   domain: "lint" },
        { id: "schema",   domain: "lint" },
      ],
      edges: [
        // 3 heavy edges into lint vs 1 light into cli — lint wins
        { from: "ci-gates", to: "per-file", kind: "DependsOn" as EdgeKind },
        { from: "ci-gates", to: "linker",   kind: "Cites" as EdgeKind },
        { from: "ci-gates", to: "schema",   kind: "Cites" as EdgeKind },
        { from: "ci-gates", to: "clap",     kind: "attaches" as EdgeKind },
      ],
    });
    expect(out.get("ci-gates")).toBe("lint");
  });

  test("declared attaches outweigh a single light edge into another cluster", () => {
    const out = computeDominantDomain({
      specs: [{ id: "lang-format", attached: ["language"] }],
      components: [{ id: "format", domain: "language" }, { id: "clap", domain: "cli" }],
      edges: [
        { from: "lang-format", to: "format", kind: "attaches" as EdgeKind },
        { from: "lang-format", to: "clap",   kind: "attaches" as EdgeKind },
      ],
    });
    expect(out.get("lang-format")).toBe("language");
  });

  test("empty input → empty map", () => {
    expect(computeDominantDomain({ specs: [], components: [], edges: [] }).size).toBe(0);
  });
});
