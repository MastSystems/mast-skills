spec: gov-cli
title: Governance CLI surface: list constitutions, describe governance, governance-for, constitution
status: active
version: 1

uses { component:List, component:Describe } from cli

References
  $list_cmd @file=cli/src/query.rs
  $describe_cmd @file=cli/src/inspect.rs

Targets
  $list_constitutions @file=cli/src/query.rs#list_constitutions
  $describe_governance @file=cli/src/inspect.rs#describe_governance
  $describe_governance_for @file=cli/src/inspect.rs#describe_governance_for
  $describe_constitution @file=cli/src/inspect.rs#describe_constitution

Depends on
  gov-constitution >= 1
  gov-domain-enforcement >= 1
  gov-compliance >= 1
  cli-api-contract >= 2

Define
  list_constitutions_subcommand:
    | the subcommand `mast list constitutions` that returns a list-shaped record set of all specs with `kind: constitution` in the corpus , surfacing per-constitution compliance
    | summary columns
  describe_governance_subcommand:
    | the subcommand `mast describe governance <domain>` that shows a domain's march file , roots , all enforced constitutions with per-constitution compliance breakdown ,
    | unenforced active constitutions , and governed spec count
  describe_governance_for_subcommand:
    | the subcommand `mast describe governance-for <path>` that resolves a file path to its governing domain via longest prefix match on roots and shows the enforced constitutions
    | with their tier and rule ranges
  describe_constitution_subcommand:
    | the subcommand `mast describe constitution <id>` that shows a constitution's tiers with their rule compositions and a per-domain compliance table
  status_label:
    | one of the three compliance status strings displayed in governance output: `CERTIFIED` when all rules in the enforced tier are certified with none waived , `CERTIFIED WITH
    | WAIVERS` when all non-waived rules are certified and at least one rule is waived , `CERTIFYING (N%)` when at least one rule is pending or uncertified with the percentage
    | reflecting the ratio of certified rules to total tier rules
  constitution_record: the list-shaped record returned by {list_constitutions_subcommand} with columns CONSTITUTION , STATUS , TIERS , CERTIFIED , CERTIFYING , UNCLAIMED
  governance_output:
    | the structured output returned by {describe_governance_subcommand} showing domain metadata , per-constitution compliance breakdown , unenforced active constitutions , and
    | governed spec count
  governance_for_output: the structured output returned by {describe_governance_for_subcommand} showing file , domain , root , and enforced constitutions with rule ranges
  constitution_output: the structured output returned by {describe_constitution_subcommand} showing tier definitions and a per-domain compliance table

Boundary
  in:
    | the four governance CLI subcommands ({list_constitutions_subcommand} , {describe_governance_subcommand} , {describe_governance_for_subcommand} ,
    | {describe_constitution_subcommand}) and their output shapes , flag sets , and compliance {status_label} rendering
  out:
    | the Tiers block syntax and tier semantics which are owned by gov-constitution ; the roots and enforces header semantics and governance binding which are owned by
    | gov-domain-enforcement ; the compliance certification states and severity modulation which are owned by gov-compliance ; the store facet methods that compute enforcement
    | indices and compliance aggregates which are owned by data-plane ; the top-level CLI surface conventions which are owned by cli-api-contract

Invariant I1.list_shaped [active]
  {list_constitutions_subcommand} is a list-shaped subcommand per cli-api-contract R9 and R10 ; it accepts --count and returns a homogeneous Vec of {constitution_record}

Invariant I2.describe_stable [active]
  each of the three describe subcommands returns one stable structured shape per cli-api-contract R10 describe_invariant

Rule R1 [active $list_constitutions]
  Given a user invokes `mast list constitutions`
  Then the subcommand returns every spec in the corpus with `kind: constitution` as a list of {constitution_record} values
    MUST kind_filter:
      | the subcommand queries the corpus for specs where the `kind` header equals `constitution` ; specs without a `kind` header or with a different `kind` value are excluded
    MUST no_status_filter: all constitutions are returned regardless of spec status (draft , pending , active) unless an explicit --status filter is provided
    MUST empty_corpus: when the corpus contains no constitution specs the subcommand returns an empty list and exits with code 0

Rule R2 [active $list_constitutions]
  Given {list_constitutions_subcommand} returns {constitution_record} values
  Then each record MUST contain exactly the columns CONSTITUTION , STATUS , TIERS , CERTIFIED , CERTIFYING , UNCLAIMED
    MUST constitution_column: the CONSTITUTION column contains the spec ID of the constitution
    MUST status_column: the STATUS column contains the spec's status field value (draft , pending , active)
    MUST tiers_column: the TIERS column contains a comma-separated list of tier names in document order
    MUST certified_column:
      | the CERTIFIED column shows the count of domains that have achieved full certification for this constitution as a fraction of total enforcing domains ; draft constitutions
      | show a dash instead of a count
    MUST certifying_column:
      | the CERTIFYING column shows the count of domains that are partially certified (at least one rule certified but not all) as a fraction of total enforcing domains ; draft
      | constitutions show a dash
    MUST unclaimed_column:
      | the UNCLAIMED column shows the count of domains that enforce this constitution with no rules certified as a fraction of total enforcing domains ; draft constitutions show a
      | dash

Rule R3 [active $list_constitutions]
  Given {list_constitutions_subcommand} is a list-shaped subcommand
  Then it MUST support --format json and --count flags per cli-api-contract R9 and R10
    MUST count_flag: --count returns the integer count of constitution records instead of the records themselves per cli-api-contract R9
    MUST format_json: --format json emits the record set as a JSON array via serde_json per cli-api-contract R10
    MUST format_text_default: --format text is the default and renders the columnar table shown in R2

Rule R4 [active $describe_governance]
  Given a user invokes `mast describe governance <domain>`
  Then the subcommand shows the domain's march file , roots , all enforced constitutions with compliance status , unenforced active constitutions , and governed spec count
    MUST domain_metadata: the output begins with the domain name , march file path , and roots list
    MUST per_constitution: for each constitution the domain enforces , the output shows the constitution ID with tier in brackets
    MUST governed_spec_count: the output ends with the count of specs governed by this domain (specs whose Targets paths prefix-match the domain's roots)
    MUST domain_not_found: when the named domain does not exist in the corpus the subcommand exits with code 1 per cli-api-contract R7 user_error_path

Rule R5 [active $describe_governance]
  Given {describe_governance_subcommand} shows per-constitution compliance breakdown
  Then each enforced constitution section MUST show certified count , pending list , waived list with reasons , and {status_label}
    MUST certified_line: a line showing `Certified:` followed by the certified rule IDs or range and a parenthesized fraction of certified rules over total tier rules
    MUST pending_line: when pending rules exist , a line showing `Pending:` followed by the pending rule IDs ; omitted when no rules are pending
    MUST waived_line: when waived rules exist , a line showing `Waived:` followed by each waived rule ID and its quoted justification ; omitted when no rules are waived
    MUST status_line: a line showing `Status:` followed by the {status_label} for this constitution

Rule R6 [active $describe_governance]
  Given {describe_governance_subcommand} renders compliance status
  Then the {status_label} MUST be one of three values determined by the compliance state of all rules in the enforced tier
    MUST certified_label: `CERTIFIED` when every rule in the enforced tier is listed in `certify:` and no rules are waived
    MUST certified_with_waivers_label: `CERTIFIED WITH WAIVERS` when every non-waived rule is certified and at least one rule is waived
    MUST certifying_label:
      | `CERTIFYING (N%)` when at least one rule is pending or uncertified , where N is the integer percentage of certified rules over total tier rules rounded down

Rule R7 [active $describe_governance]
  Given {describe_governance_subcommand} may encounter active constitutions not enforced by the domain
  Then the output MUST show an unenforced active constitutions section
    MUST unenforced_section: a section titled `Unenforced active constitutions:` listing each active constitution in the corpus that the domain does not enforce
    MUST none_label: when the domain enforces every active constitution the section shows `(none)`
    MUST draft_excluded: draft constitutions are not listed in the unenforced section because draft enforcement is advisory

Rule R8 [active $describe_governance_for]
  Given a user invokes `mast describe governance-for <path>`
  Then the subcommand resolves the file path to its governing domain via longest prefix match on roots per gov-domain-enforcement R17
    MUST prefix_resolution: the path is compared against all roots from all `.march` files in the corpus using string prefix matching
    MUST longest_match: when multiple roots match , the domain with the longest matching root wins per gov-domain-enforcement R17
    MUST deterministic: the resolution is deterministic for a given corpus state

Rule R9 [active $describe_governance_for]
  Given {describe_governance_for_subcommand} resolves a path to a domain
  Then the output MUST show the file path , domain name with march file , root , and all enforced constitutions with their tier and rule ranges
    MUST file_line: a line showing `File:` followed by the input path
    MUST domain_line: a line showing `Domain:` followed by the domain name and march file path in parentheses
    MUST root_line: a line showing `Root:` followed by the matching root prefix
    MUST constitutions_section: a section titled `Enforced constitutions:` listing each constitution with tier in brackets and the rule range or rule IDs covered by that tier
    MUST rule_range:
      | each constitution line shows the rules included in the tier , formatted as a range (e.g. `R1-R12`) when contiguous or a comma-separated list when sparse , with `(R*)`
      | appended when the tier uses the wildcard

Rule R10 [active $describe_governance_for]
  Given {describe_governance_for_subcommand} accepts an --all flag
  Then --all shows all domains with their roots and any unclaimed top-level paths instead of resolving a single file
    MUST all_flag: the --all flag is a boolean flag that conflicts with the positional path argument per cli-api-contract R5
    MUST domain_table: --all renders a two-column table with headers DOMAIN and ROOTS listing every domain and its roots
    MUST unclaimed_paths: --all appends a line listing unclaimed top-level paths (paths that do not prefix-match any domain's roots)
    MUST no_path_with_all: --all and a positional path argument are mutually exclusive ; clap rejects the combination at parse time

Rule R11 [active $describe_governance_for]
  Given a file path does not prefix-match any domain's roots
  Then the output MUST indicate no domain governance
    MUST no_domain: the Domain line shows `(none)` when the path is unclaimed per gov-domain-enforcement R16
    MUST no_root: the Root line is omitted when no domain matches
    MUST no_constitutions: the Enforced constitutions section is omitted when no domain matches
    MUST exit_success: the subcommand exits with code 0 even when the path is unclaimed ; an unclaimed path is a valid query result , not an error

Rule R12 [active $describe_constitution]
  Given a user invokes `mast describe constitution <id>`
  Then the subcommand shows the constitution's tiers with their rule compositions
    MUST header: the output begins with the constitution name , status , and version
    MUST tiers_section: a section titled `Tiers:` listing each tier in document order with its rule set value as declared in the Tiers block
    MUST constitution_not_found: when the named spec does not exist or does not have `kind: constitution` the subcommand exits with code 1 per cli-api-contract R7 user_error_path

Rule R13 [active $describe_constitution]
  Given {describe_constitution_subcommand} shows domain compliance
  Then the output MUST include a per-domain compliance table
    MUST table_header: the table has columns DOMAIN , TIER , CERTIFIED , PENDING , WAIVED , STATUS
    MUST domain_column: the DOMAIN column contains the domain name from each `.march` file that enforces this constitution
    MUST tier_column: the TIER column contains the tier name the domain enforces
    MUST certified_column: the CERTIFIED column shows the count of certified rules as a fraction of total tier rules
    MUST pending_column: the PENDING column shows the count of pending or uncertified rules
    MUST waived_column: the WAIVED column shows the count of waived rules
    MUST status_column: the STATUS column shows the {status_label} for this domain

Rule R14 [active $describe_constitution]
  Given {describe_constitution_subcommand} may have domains that do not enforce this constitution
  Then the output MUST show the count of unenforced domains
    MUST unenforced_count: a line after the compliance table showing `Unenforced domains: N` where N is the count of domains in the corpus that do not enforce this constitution
    MUST zero_valid: when every domain enforces the constitution the line shows `Unenforced domains: 0`

Rule R15 [active $describe_constitution]
  Given all governance subcommands are part of the CLI surface
  Then every governance subcommand MUST support --format json per cli-api-contract R10
    MUST list_json: {list_constitutions_subcommand} supports --format json emitting a JSON array of {constitution_record}
    MUST describe_governance_json: {describe_governance_subcommand} supports --format json emitting {governance_output} as a JSON object via serde_json
    MUST describe_governance_for_json: {describe_governance_for_subcommand} supports --format json emitting {governance_for_output} as a JSON object via serde_json
    MUST describe_constitution_json: {describe_constitution_subcommand} supports --format json emitting {constitution_output} as a JSON object via serde_json
    MUST serde_json: all JSON branches use serde_json for serialization per the workspace Rust convention ; no hand-rolled JSON escapes
