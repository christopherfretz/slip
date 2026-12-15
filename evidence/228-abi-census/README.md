# WP-228 retained-image exposure census

Build the branch at the run's original Kiln gitlink with
`cargo build --locked -p slip_cli --bin slip`. Replay the exact PLAN, DECL and
OVLY from its retained Verify store. Set `SLIP_ABI_CENSUS_CLANG_COMPAT` to the
original command compatibility major when the run does not use Clang 19.
`replay.sh` copies the store and writes one table per observer and image
plus `changed.tsv`, `summary.tsv` and the replay Verify report. Compare the
observer counts and outcomes with the original report before reading totals.
For a selected subset the provider visibility reported here is limited to
that subset.

The probe uses Kiln's linkage, emission and mangling APIs. The ordinary
Verify key walk puts both images into the pre-image's key space so one
symbol can be compared across the rename. It reports concrete function and
variable candidates, base and deleting structor variants where applicable,
and primary vtable/dynamic RTTI names. It carries provider source,
ownership and overlay membership separately from the emission verdict.

The census enumerates available evidence. Variables have a language
definition flag in place of a certified emission result. A missing provider
means none appeared in these observers. A provider in an unchanged source
file may still be rebuilt with an edited header, so compare both ABI names
in that observer. A provider in an owned, changed source file still does
not prove closure outside the database. Non-dynamic RTTI, TLS and guards,
VTTs and construction vtables, thunks, target-specific aliases, and
mangler/identity unknowns require the WP-5335 record. Counts from this
probe are partial and play no role in the plan or Verify result.
