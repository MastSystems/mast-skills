import type { BoardCorpusQuery } from "@/generated/graphql";
import { parseStatus, type SpecId, type Status } from "./types";

type BoardSpecProto = BoardCorpusQuery["specs"][number];

export interface RuleBreakdown {
  total: number;
  active: number;
  pending: number;
  retired: number;
}

export class BoardSpec {
  private constructor(
    public readonly id: SpecId,
    public readonly title: string,
    public readonly status: Status,
    public readonly version: number,
    public readonly archetype: string | null,
    public readonly filePath: string,
    public readonly ruleCount: number,
    public readonly rulesPending: number,
    public readonly rules: RuleBreakdown,
    public readonly inboundCount: number,
    public readonly attachedComponentCount: number,
    public readonly domain: string | null,
  ) {}

  static fromGraphQL(proto: BoardSpecProto): BoardSpec {
    const components = proto.attachedComponents ?? [];
    const domainCounts = new Map<string, number>();
    for (const c of components) {
      const d = String(c.domain);
      domainCounts.set(d, (domainCounts.get(d) ?? 0) + 1);
    }
    let domain: string | null = null;
    let maxCount = 0;
    for (const [d, count] of domainCounts) {
      if (count > maxCount) {
        domain = d;
        maxCount = count;
      }
    }

    let active = 0;
    let pending = 0;
    let retired = 0;
    for (const r of proto.rules) {
      const s = parseStatus(r.status);
      if (s === "active" || s === "amended") active += 1;
      else if (s === "retired") retired += 1;
      else pending += 1;
    }

    return new BoardSpec(
      String(proto.id),
      proto.title,
      parseStatus(proto.status),
      proto.version,
      proto.archetype ?? null,
      proto.filePath,
      proto.ruleCount,
      pending,
      { total: proto.ruleCount, active, pending, retired },
      proto.inbound.dependedOnBy.length,
      components.length,
      domain,
    );
  }

  toJSON(): Record<string, unknown> {
    return {
      id: this.id,
      title: this.title,
      status: this.status,
      version: this.version,
      archetype: this.archetype,
      filePath: this.filePath,
      ruleCount: this.ruleCount,
      rulesPending: this.rulesPending,
      rules: this.rules,
      inboundCount: this.inboundCount,
      attachedComponentCount: this.attachedComponentCount,
      domain: this.domain,
    };
  }
}
