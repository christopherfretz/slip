# SupportTests macro pin census

The retained -206 head ran Slip `97e6585c7` on Kiln `6c57c29bc`.
It planned 1,602 movers out of 3,889 owned units and accepted its image
after six rounds. It has 33 adopted `macro_body` keys. Removing the 29
with no other recorded refusal class yields 21 fold movers, including
four downstream YAML specializations. No individual shape releases a
downstream entity. [Head store](https://github.com/christopherfretz/slip/tree/78c843eae/evidence/206h-support)
· [Exact replay](https://github.com/christopherfretz/slip/tree/fabd57cec50717e181f57d1020b83d4ff5533cf6/evidence/219-macro-pins/out)

## How the historical count changed

D-2 OFF on the same Kiln pin had 1,408 movers and 234 keys with
`macro_body` in the pin ledger across 32 refusal sites. [Control store](https://github.com/christopherfretz/slip/tree/d14b9fec4/evidence/208a-support-off)
· [D-2 revisit §5.3](https://github.com/christopherfretz/slip/blob/a4c88d0ab/docs/design/d2-revisit.md)

The -206 ledger has 33 of those keys across 29 sites. Twenty-nine keys
list only `macro_body`, two also have `spell_rejected`, and two also
have `stay_not_honoured`. There are no new keys in this ledger class.
Of the 201 keys that left the class, 195 now move and the other six
have a pin under another class. The 195 are the entire gain set.
`llvm::ItaniumPartialDemangler` is the one lost mover, which gives
the net gain of 194.

All 29 `macro_body` ledger sites are in round one. The replay joins
their exact pin keys to the fold's block reasons. The two records
overlap on the 25 `rename_projection` keys. Eight ledger keys have
only the effective Map `macro_body` source. The fold supplies another
10 `mixed_member_invocation` keys, nine in round one and one in round
two, whose ledger class is `stay_not_honoured`. The combined census
therefore covers 43 distinct keys. The archived count of 61 tier-2
`declarative` landings measures landings rather than adopted keys.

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
fixed later pins, without a fresh image or verification pass.

The replay reproduced the final basis and its 1,602 mover keys. A
separate join against the published summaries and pin ledgers checked
every root, partition entry and released key. All 33 ledger keys
appear in exactly one of the five shape groups, as do all 10 additional
fold keys. Each released key was on the original stayer side, and its
membership among the removed keys accounts for every direct and
downstream count. Kiln provided all 59 observer-site pairs across the 29
Map sites and a matching typed witness for each distinct block members
fact. The two independently emitted replay tables agree exactly on the
control and unpartitioned removal variants. [Replay tables](https://github.com/christopherfretz/slip/tree/fabd57cec50717e181f57d1020b83d4ff5533cf6/evidence/219-macro-pins/out)

## Ranked individual releases

All five groups tie at zero downstream. The order below uses direct
releases to break that tie. The keys column distinguishes the literal
ledger count from the broader fold count.

| Group and retained gate | Keys in ledger / replay | Direct | Downstream | Next owner and reduction |
| --- | ---: | ---: | ---: | --- |
| 04, W2 `mixed_member_invocation`, declarations from an owned function-like body | 0 / 8 | 5 | 0 | Slip invocation planning. A single invocation emits declarations with opposing sides. At `ADT/BitmaskEnum.h:7170..7211` `llvm::any`, `llvm::operator^` and `llvm::operator^=` move. Three keys with no display name stay. The two `DEFINE_SIMPLE_CONVERSION_FUNCTIONS` `unwrap` keys also move. A W2 split needs a certified replacement for the entire invocation. [Body-only reduction](../../evidence/219-macro-pins/repros/mixed-body-member.cpp) |
| 03, W2 `mixed_member_invocation`, argument-spelled names and pasted names within the same expansion | 0 / 2 | 2 | 0 | Out of scope for tier 1. The `MATCHER` cases at `Testing/Support/Error.h:5718..5766` and `5767..5813` release `llvm::Succeeded()` and `llvm::Failed()` in the fold. Editing an argument cannot split the expanded declaration group. [Paste and stringize reduction](../../evidence/219-macro-pins/repros/mixed-paste-argument.cpp) |
| 02, Map tier-2 `declarative`, owned function-like macro writes a declarator and namespace braces | 4 / 4 | 1 | 0 | Slip tier-2 declarative certification. Only `llvm::yaml::SequenceTraitsImpl` moves alone, witnessed at `Support/YAMLTraits.h:72269..72287`. Two of the four keys also have `spell_rejected`. [YAML-shaped reduction](../../evidence/219-macro-pins/repros/one-invocation-root.cpp) |
| 01, Map tier-2 `declarative`, owned function-like declarator body without namespace braces | 4 / 4 | 0 | 0 | Slip tier-2 declarative certification, deferred. The `LLVM_DECLARE_ENUM_AS_BITMASK` sites at `ADT/BitmaskEnum.h:2506..2521` and `2587..2611` retain all four keys even in the broadest removal. Two keys also have `stay_not_honoured`. [Declarative body reduction](../../evidence/219-macro-pins/repros/body-declarator.cpp) |
| 05, fold `rename_projection`, owned function-like macro writes both namespace braces | 25 / 25 | 0 | 0 | Slip rule H and tier-2 definition edit, in conjunction with group 02. A Rule M file cut cannot split a specialization delivered wholly by the same invocation as the namespace braces. One witness is `LLVM_YAML_IS_FLOW_SEQUENCE_VECTOR` at `Support/YAMLTraits.h:73492..73543`. [Paired opening and body reduction](../../evidence/219-macro-pins/repros/one-invocation-root.cpp) |

Every outer definition is function-like and owned. The YAML and bitmask
definitions show include guards and no paste or stringize witness. The
`MATCHER` expansions contain a pasted declaration and an argument-spelled
function, plus a stringizing operation. Their nested definitions include
an object-like attribute, conditionally compiled warning helpers and
builtin `_Pragma` expansions. Those traits describe the expansion tree.
The adopted cause for the two keys is the W2 mixed invocation. The
replay identifies no literal macro-body pin from a read-only definition,
an object-like outer definition or a standalone tier-1 argument
spelling. [Typed shapes and membership](https://github.com/christopherfretz/slip/tree/fabd57cec50717e181f57d1020b83d4ff5533cf6/evidence/219-macro-pins/out)

The raw Map join finds 83 key/reader witnesses with an explicit
`declarative` note and 41 without a local subcause note. The latter
occur in group 05, which already has the typed `rename_projection`
fold cause. They leave the exact Map origin of those individual rows
unattributed. Another 44 reader/key combinations at reduced sites have
a refusal with a different key from that reader. They do not establish
additional causes for the joined key. None of these rows identifies a
Kiln record gap.

## Combined releases and proposed package

| Pins removed | Resulting movers | New direct | New downstream | Lost |
| --- | ---: | ---: | ---: | ---: |
| 29 exclusive `macro_body` keys, preserving the other refusal classes | 1,623 | 17 | 4 | 0 |
| 43 macro-related keys, including all 14 with another recorded refusal class | 1,643 | 36 | 5 | 0 |

The 17 direct releases in the first run are 15 YAML opening keys and
two YAML Map keys, `SequenceElementTraits` and `SequenceTraitsImpl`.
The four downstream movers are `SequenceElementTraits` specializations
for `llvm::StringRef`, `std::basic_string<char>`, the pair of two
`std::basic_string<char>` values, and fundamental types under the
`enable_if` partial specialization. All four are linked through
`primary_to_dependent`. The larger run also removes 14 keys with
independent `spell_rejected` or `stay_not_honoured` evidence. It
releases 12 more YAML keys, seven W2 keys and the downstream
`CustomMappingTraits<Map>`. That run sets aside real obligations.
[Released keys and reasons](https://github.com/christopherfretz/slip/blob/fabd57cec50717e181f57d1020b83d4ff5533cf6/evidence/219-macro-pins/out/shape-release.tsv)

Propose one Slip proof probe for the paired YAML opening and declarative
body. Use the reduced specialization first. Apply a single owned
definition edit only with rule H's all-readers agreement and
certification of both the namespace header and the projected
specialization target. Use the WP-5240 requalification evidence where
it applies, then require Clang and strict Verify to accept the exact
edited image. The 21 measured gains come from the 29-key run, which
removes 27 YAML keys and two Bitmask keys. Both Bitmask keys remain
stayers even in the broad run. Removing the 25 opening pins alone
releases zero. This keeps -215 closed and leaves the W2 and bitmask
groups deferred. The census does not establish a new Kiln record request.
[Existing producer contract](../wp/WP-447.md)

## Reduced controls

The [six controls](../../evidence/219-macro-pins/repros/README.md)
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
