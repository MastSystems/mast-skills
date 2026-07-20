import type { EdgeKind } from "@/domain";

export type PresetId = "structure" | "citations" | "domain-map" | "full-corpus";

export interface XRayPreset {
  readonly id: PresetId;
  readonly label: string;
  readonly hint: string;
  readonly edges: ReadonlySet<EdgeKind>;
  readonly layers: { readonly L6: boolean; readonly L7: boolean };
  readonly sameDomainOnly?: boolean;
}

export const PRESETS: ReadonlyArray<XRayPreset> = [
  {
    id: "structure",
    label: "Structure",
    hint: "deps · extends · connects",
    edges: new Set<EdgeKind>(["DependsOn", "Extends", "Connects"]),
    layers: { L6: true, L7: true },
  },
  {
    id: "citations",
    label: "Citations",
    hint: "spec lineage · L7 only",
    edges: new Set<EdgeKind>(["DependsOn", "Cites", "Extends"]),
    layers: { L6: false, L7: true },
  },
  {
    id: "domain-map",
    label: "Domain Map",
    hint: "attaches · connects",
    edges: new Set<EdgeKind>(["attaches", "Connects"]),
    layers: { L6: true, L7: true },
  },
  {
    id: "full-corpus",
    label: "Full Corpus",
    hint: "all edge kinds",
    edges: new Set<EdgeKind>([
      "DependsOn",
      "Extends",
      "Connects",
      "Cites",
      "References",
      "Targets",
      "attaches",
    ]),
    layers: { L6: true, L7: true },
  },
];
