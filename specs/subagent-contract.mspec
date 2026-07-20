spec: subagent-contract
title: Mast subagent role and tool-allowlist contract
status: pending
version: 1
archetype: component

uses { component:SubagentContract } from agent-experience

Targets
  $plugin_agent_spec_author @file=plugins/mast/agents/spec-author.md
  $plugin_agent_spec_explorer @file=plugins/mast/agents/spec-explorer.md
  $plugin_agent_spec_red_team @file=plugins/mast/agents/spec-red-team.md
  $plugin_agent_spec_refactor @file=plugins/mast/agents/spec-refactor.md

Depends on
  spec-access >= 1

Define
  packaged_agents:
    | the four subagent files at $plugin_agent_spec_author , $plugin_agent_spec_explorer , $plugin_agent_spec_red_team , and $plugin_agent_spec_refactor ; each is a thin
    | role-primed delegation surface that operates on the corpus via the `/mast:spec` skill and the `mast` CLI ; per {thin_agent_contract} each agent's frontmatter `tools`
    | allowlist is exactly Skill , Bash , Read with no mutating tools granted
  thin_agent_contract:
    | the contract that each member of {packaged_agents} ships as a thin subagent ; the `tools` frontmatter key is exactly the three entries Skill , Bash , Read ; the agent body
    | system-prompts the role to invoke `/mast:spec` and `/mast:spec` skills for any `.mspec` access rather than touching files directly ; Bash is granted so the agent can shell
    | out to `mast list` , `mast graph` , `mast describe` , and the underlying `mast spec` CRUD commands ; no Write or Edit tool is granted because the PreToolUse hooks would block
    | `.mspec` writes anyway and granting them would only allow non-`.mspec` filesystem writes that are out of scope for these roles
  oop_boundary_lens:
    | the analytical frame {refactor_role} applies to a candidate spec or set of specs ; encapsulation holds when a spec hides its Defines behind a stable surface (Invariants and
    | the subset of Defines other specs cite) rather than exposing internal helpers ; cohesion holds when a spec's Defines and Targets address one conceptual area rather than
    | several glued together by historical accident ; coupling is measured by the spec's inbound dependency count and the count of foreign Defines it cites , and high coupling
    | signals an interface extraction candidate ; data flow holds when Depends on edges reflect actual computational or contract dependencies rather than narrative grouping ;
    | component-vs-feature distinguishes specs that reflect architectural boundaries (long-lived , stable) from specs that reflect incremental work (drafted , graduated , possibly
    | absorbed back into component specs once stable) ; graduation new -> active is the natural moment to apply this frame because spec content has stabilized enough that boundary
    | questions have stable answers
  author_role:
    | the role primed on $plugin_agent_spec_author ; the agent authors or restructures a single `.mspec` on request ; it reads via `/mast:spec` , applies the edit , persists via
    | `/mast:spec` , and reports the resulting content
  explorer_role:
    | the role primed on $plugin_agent_spec_explorer ; the agent answers corpus questions ; it queries via `mast list` , `mast graph` , `mast describe` , and `/mast:spec` ; it
    | reports concise findings without polluting the main loop with full spec contents
  red_team_role:
    | the role primed on $plugin_agent_spec_red_team ; the agent attacks a target spec across multiple probe vectors and reports identified gaps ; it does not modify the spec ,
    | only reports findings for the user to fold back in via {author_role} or directly
  refactor_role:
    | the role primed on $plugin_agent_spec_refactor ; the agent analyzes a candidate spec or graduating feature spec through {oop_boundary_lens} ; it walks inbound deps via `mast
    | describe inbound` , outbound deps via `mast graph --edge deps` , Define citations via `mast list defines` and `mast describe cited-by` , and Target sharing via `mast describe
    | stats` ; it reports refactor proposals (split candidates , merge candidates , extract-interface candidates via Exports blocks , supersede chains) without mutating specs ; the
    | user routes accepted proposals to {author_role}

Boundary
  in:
    | {packaged_agents} as the four role-primed subagents ; {thin_agent_contract} as the uniform tool-allowlist and skill-routing rule ; {oop_boundary_lens} as the analytical frame
    | the refactor role applies ; the four role definitions {author_role} , {explorer_role} , {red_team_role} , and {refactor_role}
  out:
    | the packaging and distribution path that ships these agent files to external users (owned by claude-plugin) ; subagent prompt content beyond the role-and-tools contract ,
    | which evolves freely under each agent's body without re-specification ; harness-layer enforcement of PreToolUse hooks (owned by spec-access and claude-plugin) ;
    | non-Claude-Code subagent surfaces , which do not exist today

Invariant I1.thin_tools_only [active]
  | each member of {packaged_agents} MUST carry a `tools` frontmatter allowlist of exactly Skill , Bash , Read with no Write , Edit , or MultiEdit tools granted ; mutating tools
  | are intentionally absent so any spec mutation flows through the `/mast:spec` skill and through the PreToolUse hooks that already protect `.mspec` paths

Invariant I2.analysis_only_roles [active]
  | $plugin_agent_spec_red_team and $plugin_agent_spec_refactor MUST NOT mutate specs ; both produce analysis-only output that the user evaluates and routes to {author_role} or
  | rejects

Rule R1 [pending]
  Given
    | subagents are a Claude Code construct that allow main-loop work to delegate to fresh-context roles , and the spec-authoring patterns in this corpus (authoring , corpus
    | exploration , adversarial review , boundary analysis) recur across sessions and contributors
  Then {packaged_agents} MUST ship under {thin_agent_contract} so role delegations are consistent across sessions and external users get the same agents that contributors use
    MUST thin_tool_allowlist:
      | each agent's frontmatter `tools` allowlist is exactly the three entries Skill , Bash , Read ; no Write , Edit , or MultiEdit tools are granted ; spec mutations flow through
      | the `/mast:spec` skill which the agent invokes via the Skill tool
    MUST mast_cli_access:
      | Bash is granted so each agent can shell out to `mast list` , `mast graph` , `mast describe` , and the underlying `mast spec` CRUD commands that the `/mast:spec` skill wrap
    MUST role_primed_body:
      | each agent body system-prompts its role to invoke `/mast:spec` for any `.mspec` access -- it routes read , write , and patch modes internally ; the body forbids direct file
      | Read/Write on `.mspec` paths so the agent does not waste iterations on hook-blocked tool calls
    MUST author_role:
      | {author_role} holds ; $plugin_agent_spec_author is primed to author or restructure a single `.mspec` on request ; it reads via `/mast:spec` , applies the edit , persists
      | via `/mast:spec` or `/mast:spec` , and reports the resulting content
    MUST explorer_role:
      | {explorer_role} holds ; $plugin_agent_spec_explorer is primed to answer corpus questions ; it queries via `mast list` , `mast graph` , `mast describe` , and `/mast:spec` ;
      | it reports concise findings without polluting the main loop with full spec contents
    MUST red_team_role:
      | {red_team_role} holds ; $plugin_agent_spec_red_team is primed to attack a target spec across multiple probe vectors and report identified gaps ; it does not modify the spec
      | , only reports findings for the user to fold back in via {author_role} or directly
    MUST refactor_role:
      | {refactor_role} holds ; $plugin_agent_spec_refactor is primed to analyze a candidate spec or graduating feature spec through {oop_boundary_lens} ; it walks inbound deps ,
      | outbound deps , Define citations , and Target sharing ; it reports refactor proposals without mutating specs ; the user routes accepted proposals to {author_role}
    invariant.refactor_is_advisory:
      | $plugin_agent_spec_refactor never mutates specs ; it produces refactor proposals which the user evaluates and routes to {author_role} or rejects ; mirroring
      | {red_team_role}'s analysis-only contract
    invariant.subagents_respect_hooks:
      | PreToolUse hooks installed at the harness layer fire for every tool call regardless of which subagent invoked them ; a {packaged_agents} member cannot bypass
      | spec-access-enforcement R1 `invariant.enforcement` even if its prompt were tampered with , because the hook is enforced at the harness layer
    open: whether Claude Code namespaces plugin-shipped subagents (e.g. `mast:spec-author` vs unprefixed `spec-author`) the same way it namespaces skills ; if namespaced , every
    open: reference to a subagent in documentation and skill bodies gets the `mast:` prefix in the same documentation sweep
    open: whether a fifth agent `spec-graduator` is added later to drive the new -> active rule-chip lifecycle via `mast describe graduate` ; if so it pairs with {refactor_role}
    open: which surfaces boundary questions at the same graduation moment
