# SupportTests macro pin census

The retained -206 head ran Slip `97e6585c7` on Kiln `6c57c29bc`.
It planned 1,602 movers out of 3,889 owned units and accepted its image after six rounds. The archive is
`probes/206h-support-store` at `78c843eae`. The comparison is D-2 OFF on
the same Kiln pin, at `probes/208a-support-off-store` `d14b9fec4`,
with 1,408 movers.

## How the historical count changed

D-2 OFF had 234 keys with `macro_body` in the pin ledger across 32
refusal sites, as reported in the D-2 revisit §5.3 at
`a4c88d0ab:docs/design/d2-revisit.md`.
The -206 ledger has 33 of those keys across 29 sites. Twenty-nine keys
list only `macro_body`, two also have `spell_rejected`, and two also
have `stay_not_honoured`. There are no new keys in this ledger class.
Of the 201 keys that left the class, 195 now move and the other six
have a pin under another class. The 195 are the entire gain set.
`llvm::ItaniumPartialDemangler` is the one lost mover, which gives
the net gain of 194.

All 29 `macro_body` ledger sites are in round one. Independently, the
fold recorded 25 `rename_projection` keys and nine
`mixed_member_invocation` keys that were added in round one, and one
more `mixed_member_invocation` key in round two. These measurements
use different records and may overlap. The archived requalifier count
of 61 tier-2 `declarative` landings in round one also counts a
different unit of evidence.

## Counting pins and releases

The [replay](../../evidence/219-macro-pins/README.md) intersects the
fold and effective Map reasons with the pin keys actually adopted at
each transition. It checks each reconstructed basis and the entire
final mover set against the original store. The probe assigns every
key to one group from the recorded causes and macro shapes. At a Map
site it joins the original refusal and per-reader pin to the claim's
`cause` notes. Kiln's preprocessing record supplies the definition
identity, macro form, ownership, conditionals and paste or stringize
operations. Its declaration extents distinguish written arguments
from names and braces produced by a replacement list.

Each group is then removed from the final pin set and the recorded
survey fold runs again. Direct releases are removed keys that become
movers. Downstream releases are new movers outside that group.
Removing all macro keys together also tests for groups that only
release movers in combination. A second combined run preserves keys
with another recorded hard refusal class. These are fold results on
fixed later pins. The exercise makes no edit and does not judge a
new image.

## Reduced controls

The [three controls](../../evidence/219-macro-pins/repros/README.md)
compile with Clang 19 and reproduce against the same Kiln pin.

- A function-like owned macro delivers both namespace braces and a
  specialization. Slip records `rename_projection` for the root and
  `declarative` for the primary name in the body. Either pin alone
  keeps both keys. Removing both frees two in the fixture. The
  existing Rule M cut works at a file-text boundary, so an opening
  whose only mover is delivered inside the same invocation would need
  an edit to the owned replacement list or an independently certified
  change to the invocation.
- One invocation delivers a declared-only function and a moving
  class. The names come from arguments, and the declaration heads
  come from the body. W2 records `mixed_member_invocation` and
  keeps the invocation on one side. Tier 1 can rewrite a name inside
  an argument. Splitting that complete invocation requires a different
  proof.
- A call spelled in one argument already moves through the tier-1
  path while the macro body still calls the retained function. This
  fixture has no macro pins.
