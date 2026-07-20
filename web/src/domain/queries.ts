// GraphQL query definitions live with the domain layer. Together with
// `./parse.ts` and `./types.ts` this is the entire boundary surface against
// the generated schema; no other module imports from `@/generated`.

import { graphql } from "@/generated";

export const BoardCorpusQueryDoc = graphql(`
  query BoardCorpus {
    specs {
      id
      title
      status
      version
      archetype
      filePath
      ruleCount
      rules { status }
      inbound { dependedOnBy }
      attachedComponents { id name domain }
    }
  }
`);

export const SpecDetailQueryDoc = graphql(`
  query SpecDetail($id: SpecIdGql!) {
    spec(args: { id: $id }) {
      id
      title
      status
      version
      archetype
      filePath
      ruleCount
      formatted
    }
  }
`);

export const SpecNeighborhoodQueryDoc = graphql(`
  query SpecNeighborhood($id: SpecIdGql!) {
    spec(args: { id: $id }) {
      id
      title
      status
      version
      archetype
      filePath
      ruleCount
      refCount
      targetCount
      formatted
      rules { ruleId status normativePrefix }
      deps { imported }
      extends { parent }
      attachedComponents { id name domain }
      blockedBy { id title status }
      targets { filePath method symbol }
      defines { key }
      invariants { key }
      inbound {
        dependedOnBy
        extendedBy
        citedBy { citingSpec citingRule }
      }
    }
  }
`);

export const XRayCorpusQueryDoc = graphql(`
  query XRayCorpus {
    specs {
      id
      title
      status
      blockedBy { id }
      rules { status }
    }
    xrayEdges { from to kind }
    components { id name domain componentKind }
  }
`);
