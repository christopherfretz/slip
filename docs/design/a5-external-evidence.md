# A5 evidence for a closed compilation database

## Kiln interface sketch

- An A5-dependent placement or requalification answer returns the complete canonical external-macro dependency names for its exact cuts and directive sites, with `Unknown` if Kiln cannot close aliases, token pastes or provenance.
- For a normalized compile command, Kiln certifies each requested name's external replacements as `HeadNeutral` (including proven absence), `NonNeutral` with provenance, or `Unknown`; placement and `RequalSession` consume an allowlist proved across the entire closed database.

## Reproduction

On Kiln `192f8a590305cd13a38734f1fe2fea8c4a7a4ba5`, run
`cargo test -p slip_kiln --test zz_a5_external_macros -- --nocapture` on
Linux with glibc and libstdc++. Three witnesses use the full Kiln preprocessing
record and Kiln's token kinds.

- `-D 'M=namespace hidden {' -UM -DM=2 -DUSE_DEFAULT` preserves both
  replacements and the intervening removal. The first replacement has scope
  tokens. The implicit `USE_DEFAULT` replacement has one preprocessing number.
  `PpRecord::defs`, `MacroDef::body` and `PpRecord::undefs` already answer
  these command-line questions, including the definition removed by `-U`.
- In an `-isystem` header, a conditional `#define PLACEMENT_SWITCH namespace
  alternate {` is a skipped macro name and extent with `ALTER` absent. With
  `-DALTER`, its executed definition has a typed namespace token and brace.
  A skipped row or an unentered header cannot prove replacement neutrality.
- A single ordinary `#include <cstdlib>` records 17 platform macros with
  scope tokens on the test host. They include `__BEGIN_DECLS`,
  `_GLIBCXX_BEGIN_EXTERN_C` and `_GLIBCXX_BEGIN_NAMESPACE_CXX11`. A global
  all-platform check rejects this ordinary configuration.

## Slip aggregation

Use the complete normalized observer set in a declared closed-world plan.
Slip's CDB builder expands response files and deduplicates identical commands
with an origins list. Each distinct command needs its own complete producer
answer. An excluded compile command, a failed observation, incomplete
predefines or restored definitions without complete provenance leave the
affected name unavailable for A5. Report the observer, macro and reason in
`summary.json` under `a5`, alongside the existing round assumptions.

The coordinator can collect the per-command evidence from the round-zero
survey parse before folding. Workers receive the resulting allowlist as part
of the exact planning request. Both direct placement and all embedded split,
retained-opening and directive checks consume it. A new or unknown dependency
keeps that answer on the default A5-off path. The force-off option supplies an
empty allowlist.
