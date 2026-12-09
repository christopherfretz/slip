# Macro viability: assessment and design (2026-12-09)

Design pass of 2026-12-09: what macro sites the migration can support. Builds on
`docs/design/notes/macro-sites.md (branch probes/design-macro-sites)` (places, landings, the lemma,
tiers 0/1/2, KM-1/KM-2/KM-3) and does not restate it. Clang proofs:
`docs/design/notes/macro-viability-cxx/` (`run.sh` rewrites `RESULTS.txt`;
clang 19.1.7, 28 lines, all as predicted).

## 0. Summary (plain words)

1. The macro path is viable: no macro site class found on lib/Support, the SupportTests closure or lib/IR is beyond what C++ and Kiln's records allow.
2. Key fact: a namespace move never rewrites the last part of a name, only the `llvm::...` in front of it. In `llvm::X86::FEATURE_##ENUM` the `llvm::X86` is ordinary written text in the `#define` line; Slip edits that and leaves the glued part alone.
3. The whole SupportTests blocker (121 sites) is two to four `#define` lines in `X86TargetParser.cpp`. Kiln already records what is needed (checked on a real Kiln dump; clang proof p1).
4. The same mechanism covers about 65 % of lib/IR's macro refusals (`case Intrinsic::VPID:` under the X-macro `.def` files; proof p2). The `.def` lists themselves are never edited.
5. Cost to the SupportTests proof: 2 new Slip packages and 1 small Kiln acceptance package, behind the macro packages already in flight (WP-369, 373, 374). No Kiln design work on that path.
6. A second wave (1 new Kiln record, 1 already designed, 2 Slip packages) covers the rest of lib/IR: names with no written qualifier at all (`CLASS##Info`, `DELEGATE(LoadInst)`).
7. Always refused: a root name that is itself glued or only stringized, and one `#define` whose uses need two different spellings. None found in the three corpora. Cure: keep that family in one namespace (automatic) or a one-line hand edit fed back as input.
8. `namespace llvm = mason;` cannot help: it does not compile while any dependency still declares `namespace llvm` (p3). A `using namespace` bridge silently changes what dependency code calls (p4). Neither is used.
9. To know today: a refused macro site does not fail the plan, it pins its target to stay in `llvm`. lib/Support leaves 12 entities behind that way, lib/IR 70. The curve does not print this; package M-0 makes it print.
10. Not macro, but next: code inside `assert(...)`/`LLVM_DEBUG(...)` is invisible in a Release build, and tblgen-generated `.inc` files (8638 sites on lib/IR) are not ours to edit.
11. Unknown until run: the SupportTests closure has never got past planning, so apply/build/test fallout behind the 121 sites is unseen. The theory of the 121 is a prediction; one kept run confirms it (step 0).

## 1. Census

Sources: kept runs `<corpus>/migrate/llvm-mason-7194`
(lib/Support, 151 units, main of 12-08) and `llvm-mason-4567` (lib/IR, 75 units,
Kiln 47b1fb4c4, main 76aeb7189, before WP-373/374); the closure numbers of
WP-364 and WP-373's handback; `grep` over the LLVM 19.1.7 sources. "Sites" are
refused sites with `macro=true` in `pins-explain.1`. There is no kept run of the
closure, so its rows are from WP docs. Rows marked (P) are predictions from
reading the definitions, not from a run.

Classes, by where the tokens of the name are written:

- **A** whole name in an argument (tier 1).
- **B** whole name in a replacement list (tier 2).
- **C** split name: the qualifier and the rest come from different places.
  - C1 leader through anchor written in a body, tail from an argument or `##`
    (`Attribute::ENUM_NAME`, `Instruction::OPC`, `Metadata::CLASS##Kind`).
  - C2 namespace qualifier written in a body, anchor from an argument
    (`Intrinsic::VPID`).
  - C3 namespace qualifier written in a body, anchor made by `##`
    (`llvm::X86::FEATURE_##ENUM`).
  - C4 no written qualifier, anchor from an argument that cannot be edited at
    the invocation because another use pastes, stringizes or declares it
    (`static_cast<CLASS_TO_VISIT &>` beside `visit##CLASS_TO_VISIT`).
  - C5 no written qualifier, anchor made by `##` (`CLASS##Info`).
  - C6 qualifier from an argument in a declarative landing
    (`CLASS::op_begin()` of `DEFINE_TRANSPARENT_OPERAND_ACCESSORS`).
- **D** names declared through a macro (`FEATURE_##ENUM,`; gtest's
  `Suite_Name_Test`; `struct ENUM_NAME##Attr`). Nothing to write: the
  declaration moves with the namespace block around it.
- **E** dropped: argument text no expansion delivers (`assert` under `NDEBUG`).
- **G** generated includes (`Attributes.inc`, `IntrinsicImpl.inc`).

### 1.1 lib/Support (151 units; plan refusal-free in 5 rounds)

| Class | Refused sites, round 1 | Example | Mechanism |
|---|---|---|---|
| A | 20 `crossing` | `include/llvm/Support/JSON.h:317` `LLVM_UNLIKELY(!isUTF8(V))`; `Endian.h:62` `LLVM_ASSUME_ALIGNED(...)`; `YAMLTraits.h:2144` `LLVM_YAML_IS_FLOW_SEQUENCE_VECTOR(llvm::yaml::Hex64)` | landed WP-366; over-refusals go with WP-374 (in flight) (P) |
| B | 10 `macro_body` | `lib/Support/CommandLine.cpp:2224` `PRINT_OPT_DIFF(bool)` (`OptionValue<T>` in the body) | WP-369 + WP-373 (in flight); `Parallel.h` `GET_THREAD_INDEX_IMPL` already respelled on the branch |
| C | 0 | | |

All 30 carry a pin: 12 distinct entities (`isASCII`, `isUTF8`, `PickAlignment`,
`OptionValue`, `Hex8..Hex64`, `BinaryStreamReader`, ...) stay in `llvm` today
because a macro site was refused. Sites edited through macros: not printed by
any report (package M-0).

### 1.2 SupportTests closure (297 units; plan refused, 5 rounds, `pin none`)

| Class | Count | Example | Mechanism |
|---|---|---|---|
| A | 485 `crossing` before WP-366; after WP-366/374 not reported | 7748 `EXPECT_*/ASSERT_*` lines and 1177 `TEST*` lines in `unittests/Support`; 30 `LLVM_YAML_*` | landed WP-366, WP-365 (G-str); WP-374 in flight |
| B | 197 `macro_body` before; 227 -> 117 in round 1 with WP-373; blocked `YAMLIOTest.cpp`, `LEB128Test.cpp`, `xxhashTest.cpp`, `Host.cpp` | body names of test-local macros | WP-369/373 in flight |
| C3 | **121, all `pin none`**: `X86TargetParser.def` `X86_FEATURE_COMPAT` 96, `X86_FEATURE` 25 | `lib/TargetParser/X86TargetParser.cpp:49` `{X86::FEATURE_##ENUM}`, `:740`/`:742` `llvm::X86::FEATURE_##ENUM`, `:772` `case X86::FEATURE_##ENUM:` | **not designed before this document**: §3.1 |
| C1 | 0 refused (P) | `include/llvm/Demangle/ItaniumDemangle.h:2602` `Node::K##X` (keeps: `Node` moves with its user) | §3.1 when it needs an edit |
| D | 126 invocations in `X86TargetParser.def` under `X86TargetParser.h:59` `FEATURE_##ENUM,`; every `TEST(...)` | | nothing to write |
| E | 1697 `assert(` and 167 `LLVM_DEBUG(` lines in the closure directories, 26 of them spell `llvm::` | `-DNDEBUG`, `LLVM_ENABLE_ASSERTIONS=OFF` in the corpus build | §6.1 |

Why 121 (P; consistent with every number, to be confirmed by one kept run, §5
step 0). 96 + 25 is exactly the set of invocations that expand `X86_FEATURE` as
defined at `:48` (the 96 through the `.def`'s default `X86_FEATURE_COMPAT ->
X86_FEATURE`). The `:740` and `:772` definitions cover 96 + 5 = 101, so they are
not the residue. Round 1 refuses the reroot at `:740`/`:742` (pasted anchor,
class X today) and pins `ProcessorFeatures` to stay in `llvm::X86`; from round 2
`X86::FEATURE_##ENUM` at `:49`, read at file scope after `using namespace`,
needs a rooted qualifier and is class X again, with no holder a pin could move:
`pin none`. Proof p1 shows both states: with the enum moved, only `:740`/`:742`
need an edit; with the enum pinned, `:49` and `:772` need one too; in both, an
edit of the written qualifier alone compiles and runs to the same result.

### 1.3 lib/IR (75 units alone; plan refused; 572 macro sites of 10672)

| Class | Sites | Where | Mechanism |
|---|---|---|---|
| C2 | about 233 (P) | `VPIntrinsics.def` 185 under `lib/IR/IntrinsicInst.cpp:432` `case Intrinsic::VPID: return MASKPOS;`, `:543`, `Verifier.cpp:5439`; `ConstrainedOps.def` 48 under `Function.cpp:1535`, `FPEnv.cpp:100` | not designed: §3.1, §3.2 |
| C1 | about 141 (P) | `Attributes.inc` 102 under `Attributes.cpp:306` `.Case(#DISPLAY_NAME, Attribute::ENUM_NAME)`, `:315`, `:2374`; `VP_PROPERTY_FUNCTIONAL_OPC` 8 (`Instruction::OPC`); `Metadata.def` 31 (`Metadata::CLASS##Kind`, `DebugInfo.cpp:1787`) | not designed: §3.1 |
| B | about 80 (P) | `DEFINE_/DECLARE_TRANSPARENT_OPERAND_ACCESSORS` 52 (`OperandTraits<CLASS>` in `OperandTraits.h:125`), `clEnumValN`/`clEnumVal` 13, `STATISTIC` 8, `INITIALIZE_PASS*` 5, 2 others | WP-373 (in flight; this run predates it). The accessors' `CLASS::op_begin()` is C6: KM-3 |
| C4/C5 | 56 `pasted` + 26 `crossing` | `InstVisitor.h:208` `DELEGATE(IntrinsicInst)` 25; `Metadata.def` 31 under `LLVMContextImpl.h:1525` `DenseSet<CLASS *, CLASS##Info> CLASS##s;`; `DebugInfoMetadata.cpp:422` `CLASS##Info::KeyTy(...)` 26 | not designed: §3.3 |
| other | 36 | `spell_rejected` 32, registry and pass-dependency 2, `tag_declares` 1, 1 | not macro causes |
| G | 8638 `rebuilt`, not counted above | `IntrinsicImpl.inc` | §6.2 |

70 distinct entities pinned by macro sites; 41 sites `pin none`. The volume is
inflated by selecting lib/IR alone (stayers 3082, movers 1986): `Intrinsic::`
and the instruction classes are declared in headers whose other users are
outside the selection, so users and targets land on different sides. In a
whole-LLVM selection most of these sites are `keep` (P). The mechanism is
needed either way: dependencies that never migrate produce the same split.

## 2. Verdicts

| Class | Verdict | By |
|---|---|---|
| A whole name in an argument | SUPPORTED | WP-366 landed; WP-374, WP-365 in flight |
| B whole name in a body | SUPPORTED once landed | WP-369 (trusted base), WP-373 |
| C1 head through anchor in body, tail elsewhere | DESIGNABLE, no new Kiln record (one accessor, KM-5) | §3.1; existing `WrittenRefs` rows, KM-1, KM-2 |
| C2 qualifier in body, anchor from argument | DESIGNABLE, no new Kiln record | §3.1; `Origin::Arg` |
| C3 qualifier in body, anchor from `##` | DESIGNABLE, no new Kiln record | §3.1; `PpRecord::made` |
| C4/C5 no written qualifier | DESIGNABLE, one new Kiln record | §3.3; KM-4 carried fates |
| C6 declarative landing | DESIGNABLE (designed 12-08, unbuilt) | KM-3 placement certificates |
| D declared through a macro | SUPPORTED | nothing to write |
| E dropped text | SUPPORTED by a second observer configuration | §6.1 |
| R1 a qualifier component that is itself made by `##` or `#`, or comes from an argument that is also pasted into another name | REFUSE-ONLY | proof p6b: respelling the argument renames the made declaration `llvm_Foo_reg` |
| R2 one written qualifier whose landings need different namespaces | REFUSE-ONLY for the edit; cured by pins | proof p6a: no single text compiles; pinned together or moved together it does |
| R3 a name only ever stringized | REFUSE-ONLY (policy S, 12-08 proof a4) | the string is program output |
| R4 a body that is not an owned file (`-D`, built-in, dependency header) | REFUSE-ONLY | nothing to write to |
| R5 a name consumed by a directive (`#if`, `_Pragma`) | REFUSE-ONLY | not a parsed reference |

Found in the three corpora: R1 0, R2 0 (P: one enum, one class hierarchy per
family), R3 counted by `stringize_only_runs`, R4 system macros only.

**What the migration does with a refuse-only site**, in this order:

1. *Pin (automatic, today's behaviour).* The target stays in the old root; the
   old spelling stays valid because `llvm` remains a real namespace (two-view).
   Sound, no input needed. This is the answer to "can the image keep `llvm::X`
   valid for pasted spellings": yes, per entity, by not moving it. Its cost is
   that the entity is not migrated, which M-0 makes visible.
2. *Supplied edit (input, package M-6).* For `pin none`: the operator gives the
   replacement text for one byte range of an owned file (the hand-edited
   `#define`). Slip parses the after-image with Kiln and verify judges it as any
   edit, by digests; it carries no spelled obligation, so the unit is at best
   verified by outcome and the site is listed.
3. *Allow-list.* Only for R3/R5, where no C++ meaning is at stake: the site is
   named in the plan's inputs and reported in every summary.

**Not used:**

- `namespace llvm = mason;` is ill-formed wherever `llvm` is still declared as
  a namespace, in either order (p3). Dependencies that never migrate make that
  every translation unit. Legal only when nothing is left in `llvm`.
- `namespace llvm { using namespace mason; }` keeps the pasted spelling
  compiling and silently changes the callee of unqualified calls in dependency
  code that lives in `llvm` (p4: exit 1), and stops working for `llvm::X86::...`
  as soon as `llvm::X86` keeps a view of its own (p4, nested view: ill-formed).
- Using-declarations in the old root (`namespace llvm::X86 { using
  mason::X86::F; using enum mason::X86::F; }`, p4) are sound for qualified
  spellings and need C++20 for enumerators. Kept as a possible later tool for
  R1; not planned, because C1 to C5 make it unnecessary for every site found.

## 3. Design

### 3.1 Head sites (C1, C2, C3): edit the written qualifier, never the anchor

Terms from `spec/migrate.md` §11: a written name is rows `c0 .. cn` (Kiln
`WrittenRefs`, one row per component, linked by `qualifier`); the **anchor**
`ca` is the first component naming neither a namespace nor an alias (RQ-14).
New term: the **head** is `c0 .. c(a-1)`, the namespace qualifier run, with its
leading `::` if written. It can be empty.

Observation. Every outcome of P0 that writes (`reroot`, `spell`) changes only
the head. The anchor's spelling and the tail are never rewritten by a namespace
move. So the editability of a name is the editability of its head, plus the
anchor only when the head is empty.

Rule H1 (classification, replaces "X when a component from the leader through
the anchor is X, or the terminal's whole written name is not editable"). The
tail never decides. With "written" meaning Kiln's `written_range` answers
`File`, `Arg` or `Body` for the span, not `Mixed`, `Made`, `NotAFile`,
`Directive`, `Regrouped` or `Unknown`:

- (a) leader through anchor written in one place: the site is that range, at
  that place's tier, exactly as today. New is only that a tail from an argument
  or `##` no longer makes it class X. This is C1 (`Attribute::ENUM_NAME`,
  `llvm::Attribute::ENUM_NAME`, `Metadata::CLASS##Kind`).
- (b) anchor not written there (an argument used in the body, or a `##`
  result), head not empty and written in one place: a **head site**. This is C2
  and C3.
- (c) anchor not written, head empty: a carrier site (§3.3). C4 and C5.
- Class X remains for a head that is not written in one place.

Rule H2 (the edit of a head site). `replace(head range, rooted path of N')`,
where the head range is Kiln's `Written{file, lo, hi}` for the head span (first
head token through last head component, not the `::` after it) and N' is the
namespace the requalifier chose. Always rung 3 (rooted), as every tier-2 edit,
whatever the head's place. The `::` in front of the anchor is not touched, so
Slip needs no location for it and writes next to no made token.

Rule H3 (landings and unanimity). The site is the head's byte range. Its
landings are all row groups, in all observers, whose head has that range: one
per expansion of the definition, including every `DefIx` read from the same
bytes. Per landing the requalifier computes P0 for the whole name as today,
with the landing's own anchor entity. All landings must agree on N' (U).
Disagreement is `family_split`, with pins: the movers among the landings' anchor
entities, which makes the family land on one side in the next round (p6a). The
enumerators of one enum, the usual family, already move or stay together.

Rule H4 (the lemma's conditions, on the head tokens only). From `fates` (KM-1)
of each head token, exactly WP-373's judge restricted to the head: (C) every
`Delivered` landing of a head identifier is a head row of this site, (P) none is
`Pasted`, `Invoked`, `Directive`, `Unrecorded`, (S) a `Stringized` landing only
beside a delivered one. Nothing is asked about the anchor's tokens: they are not
edited. A head token directly joined by `##` is `Pasted` by Kiln's own answer
and refuses.

Rule H5 (new text is inert). No identifier of the rooted path may be a
parameter name of the definition (it would be substituted) or the name of a
macro defined at any landing (it would be expanded): `captured`. Both are Kiln
answers (`param_uses`, the record's definitions). WP-373 writes text into bodies
already; if it does not have this check, it is a finding on WP-373, not a new
rule here.

Why it is correct (p1, p2). After the edit each landing's token stream differs
from before in the head tokens only. A rooted path names N' wherever it is
read. Qualified lookup of the unchanged anchor in N' does not depend on the
place of use. So the landing reads the same entity iff the anchor's entity is a
member of N' in the after-image, which is the per-landing check of H3 and what
verify then observes.

Where the edit must not go (p2, p5). Respelling the `.def`'s argument
(`BEGIN_REGISTER_VP_INTRINSIC(::llvm::Intrinsic::vp_add, ...)`) breaks the
definition that declares the enumerator ("expected identifier") and any that
pastes it ("pasting formed 'visit::'"). Tier 1's own conditions already refuse
it: the argument has a declaring or pasted landing. No special case is needed.

### 3.2 X-macro `.def` files under several definitions

A `.def` is a list (the invocations, with bare identifiers, strings and numbers
as arguments) plus N definitions written in its includers and, as defaults, in
the `.def` itself. Design decisions:

- D1. **Every `#define` is its own site set.** A replacement list is one
  `DefIx` with its own bytes; its head sites (§3.1) collect the expansions of
  that definition only. Two includers' definitions of the same macro name share
  nothing and need no coordination: their edits are in different bytes. Proof
  p2 edits three definitions independently.
- D2. **The list is edited only by tier 1's rules.** An argument is respelled
  at the invocation only if every landing under every definition is a reference
  that wants the same text. A list item that is declared, pasted or stringized
  under any definition fails (C)/(P)/(S) and the edit goes to the bodies (§3.1,
  §3.3) or is refused. In practice lists are never edited.
- D3. **Forwarding defaults are followed by Kiln.** `X86_FEATURE_COMPAT(ENUM,
  STR, PRIORITY) -> X86_FEATURE(ENUM, STR)` passes the argument on; the landing
  belongs to the innermost definition that holds the head. Refusals and pins are
  reported at the outermost invocation, as today.
- D4. **The includer's namespace block does the declaring half.** `namespace
  llvm { enum E { #include "x.def" }; }` moves by the ordinary tier-0 edit of
  the block's opening. Declared names made from the list (class D) need nothing.
- D5. **A header-held definition is a shared site.** The same `#define` bytes
  seen from many units are one site; claims merge at the fold like any header
  edit, and (U) is over all observers.
- D6. **Generated lists are read, never written** (`Attributes.inc` in the
  build tree). Their C1/C2 sites are edits of the includer's `#define`, which is
  owned. Names written inside generated text are class G (§6.2).

### 3.3 Carrier sites (C4, C5): no written qualifier

The name has an empty head and its anchor is an argument token or a `##`
result, used at a fixed position of a replacement list: the **carrier**, body
token `tok` of definition `def` (the parameter, or the first operand of the
paste chain). Kiln already names it from the delivered token: `Origin::Arg{exp,
use_tok, ..}` and `Made{body: (first, last), ..}`.

Rule I1 (the edit). `insert(at, rooted path of N' + "::")` where `at` is the
file offset of the carrier token, from Kiln (KM-5). Never after a `##`, never
before a `#`: the carrier is the first operand of its chain and the body token
before it is neither operator, both read from Kiln's record of the definition
(p5: inserted before the carrier compiles; after `##` is "pasting formed
'LoadInst::'").

Rule I2 (conditions). From KM-4, for every expansion of the definition, what
the carrier delivered: (C) the first delivered token is the leader of a row
group of this site in every expansion, with nothing delivered `Empty` or as a
non-name (`DELEGATE(int)` would make `::llvm::int`); (P) the carrier is not
stringized, not the name of an invocation on rescan, not forwarded into a
nested invocation's argument (v1 refuses `forwarded`; relax with data); (U) all
landings want the same N'. H5 applies to the inserted text.

Rule I3. A carrier site and a tier-1 site can exist for the same reference (the
argument at the invocation, the carrier in the body). Tier 1 is tried first; the
carrier site is used when tier 1 refuses by (C)/(P)/(S). One reference never
gets both edits: the claim records which place was taken, and the fold refuses
a mix across observers (`placement_split`).

C6 (declarative landings such as `CLASS::op_begin()`) is KM-3 of the 12-08
design, unchanged; it is listed in the plan as its own pair of packages.

### 3.4 Verify (trusted base)

Today (`spec/verify.md` §10, WP-369): `Obligation := file, lo, hi, key`,
answered by references whose name range ends at `hi`; at tier 2 every expansion
must answer with the key. A split name has no name range in the body (§10.7's
named hole), and its landings have different keys by construction (one per
enumerator). Extension:

```
HeadObligation := file, hi, members: [(ident, key)]
```

- The **carrier** of a reference's anchor is where the anchor is written or
  carried: the anchor's own range when it is written; else the body token of
  the parameter that delivered it (`Origin::Arg.use_tok`), or the body tokens
  of its paste chain (`Made.body`), as file ranges from Kiln (KM-5).
- `hi` is the end of that carrier. For case (a) it is the end of the edit's
  range, as in §10 today; for head and carrier sites it lies after the edit and
  is carried into the after-image by the edit map like any offset.
- `ident` is the anchor's spelling as Kiln's row gives it; `key` is the key of
  the anchor component's entity. The tail is not in the obligation: it is
  member lookup inside the anchor's entity, which a qualifier cannot change,
  and the digests compare it. `ident` is an identity, compared whole; nothing
  is built from it.
- A reference **answers** when its anchor's carrier ends at `hi`. It **holds**
  when `(its ident, its key)` is a member. An answer with an ident that has no
  member, or with another key, fails the obligation. A member nobody answers is
  unseen, as today.
- The map refuses `uses_disagree` when one ident arrives with two keys
  (WP-369's strictness kept). Case (a) has one member; head and carrier sites
  one per distinct anchor (121 at `X86TargetParser.cpp:49`).
- G-str is unchanged: a head edit changes no stringized text unless a head
  token has a `Stringized` landing, which (S) already governs.

This closes the named hole exactly where an edit is written; pasted uses with
no edit stay digest-only, as before.

### 3.5 Counters and refusal causes

`m4.rq.head.sites`, `.landings`, `.written`; `m4.rq.head.<cause>` with causes
`mixed_head`, `pasted`, `invoked`, `directive_use`, `record_gap`,
`use_unrecorded`, `stringized_only`, `captured`, `family_split`;
`m4.rq.carrier.*` with those plus `forwarded`, `non_name`, `after_paste`,
`placement_split`. Reasons stay `macro_body` and `pasted` so the round tables
keep their meaning. New in every summary (M-0): `macro_held`, the number of
distinct entities pinned by a site with `macro=true`, and `macro_pin_none`.

## 4. Kiln records

Existing and sufficient for the edits of §3.1 and §3.2 (all on Kiln
`origin/main` 903e4ca87; Slip pins cd09cc6ba, so a pin move is part of the
path). Verify's carrier (§3.4) adds one accessor over existing data, KM-5:

| Record | Shape | Answers |
|---|---|---|
| `WrittenRefs` rows | `WrittenRef{range, entity, found, qualifier: RefQualifier, role, ..}`, one per component | the head's components and their spans; which component is the anchor |
| KM-2 `PpRecord::written_range(sm, span)` | `Ok(Written{file, lo, hi, place: File / Arg{exp,arg} / Body{def,toks}})` or `NoWritten::{Mixed, Made, NotAFile, Directive, Regrouped, Unknown}` | H1, H2: the head's bytes and place |
| KM-1 `PpRecord::fates(sm, at)` | `[(Option<ExpIx>, Fate::{Delivered{at}, Stringized{made}, Pasted{made}, Dropped, Invoked, Directive, Unrecorded})]` | H4 |
| `PpRecord::made(sm, loc)` | `Made{base, exp, kind, from, body: Option<(u32,u32)>, operands, arg, ..}` | the pasted anchor: its chain's body tokens and spelling |
| `Origin::Arg{exp, arg, use_tok, from, index}` | per delivered token | the argument anchor: which body parameter carried it |
| `PpRecord::param_uses`, definitions | `ParamUse::{Plain, Stringized, PasteOperand}` | H5; I1's operator neighbours |

Checked on a real dump (Kiln build of 12-07, `-fkiln-dump-pp-record`):
`made x.def:58:paste(b5..b7) FEATURE_AVX = x.def:58:b5 ## x.def:58:a0@b7[0]`
for `case llvm :: X86 :: FEATURE_ ## ENUM :`. The qualifier tokens are b1..b3,
ordinary body tokens.

Requests:

- **KA (acceptance, no design; critical path).** Tests on Kiln main that pin
  the answers §3.1 relies on, for `#define F(E) llvm::X86::FEATURE_##E`, `#define
  G(ID) case Intrinsic::ID:` and a forwarding default: (1) `WrittenRefs` has a
  row for each written qualifier component with its body token as `range`,
  linked to a terminal whose range is the made (or argument) token; (2)
  `written_range` over the qualifier components' span is `Body{def, toks}`, not
  `Mixed` or `Made`; (3) `fates` of each qualifier token is one `Delivered` per
  expansion; (4) the same through `X86_FEATURE_COMPAT -> X86_FEATURE`. Any case
  that fails is fixed in the same package.
- **KM-5 body token range (small; critical path).** `PpRecord::body_tokens(def,
  first, last) -> Written` (file, lo, hi of replacement-list tokens by index).
  Answers the carrier of §3.4 and `at` of I1. If `written_range` already answers it for a body token index, this is
  an acceptance test only.
- **KM-4 carried fates (new record; second wave).**
  `PpRecord::carried(def, tok) -> [(ExpIx, Carried)]` for a body token that is a
  parameter use or the first operand of a paste chain; `Carried::{Delivered{first:
  Loc, count: u32}, Empty, Stringized{made}, Pasted{made}, Forwarded{exp, arg},
  Invoked{exp}, Directive{exp}, Unrecorded}`. One entry per expansion of `def`,
  complete in the sense of `check_fates`. Answers I2: what an inserted token in
  front of that position would precede, in every expansion. It is the forward
  record KM-1 gives written tokens, for positions KM-1 leaves empty
  (parameters and operators).
- **KM-3 placement certificates** (12-08 design, unchanged) for C6.

No record is asked to carry a decision of Slip's, and Slip derives no token
boundary: head ranges, carriers and operator neighbours are all Kiln's.

## 5. Fastest proof plan: SupportTests before/after

Goal: the closure (297 units) plans refusal-free, applies, builds with clang,
and `SupportTests` gives the baseline (1350 tests: 1339 pass, 11 skipped) in
both images.

Step 0 (coordinator, no code, now): one closure run with `--keep` on the
WP-373 branch; read `pins-explain.*`. Done means: the 121 sites are confirmed
at `X86TargetParser.cpp:49` (or the real location is known), and the count of
`crossing` left after WP-374 is known. If the cause is not class C3, say so
before M-2 starts.

In flight, unchanged: WP-369 (trusted base, tier-2 ranges) -> WP-373 (tier-2
requalify) and WP-374 (argument fates), with the Kiln pin move they need.

New packages:

| # | Owner | Package | Depends on | Done means |
|---|---|---|---|---|
| M-0 | Slip | Macro line on the curve: `macro_held`, `macro_pin_none`, macro sites edited by tier, in `summary.json` and the history line | none | the lib/Support curve prints them; today's values are 12 held, 0 pin none (round 1) |
| KA | Kiln | Acceptance cases of §4, with KM-5 | none | the four cases and the KM-5 accessor pass on Kiln main; the pin move that carries them is its own Slip package |
| M-1 | Slip, trusted base | `HeadObligation` in verify and in the edit map (§3.4) | WP-369, KA pin | tests: a head edit with a wrong N' fails for exactly the idents it breaks; an ident with no member fails; unseen stays unseen; the p1 and p2 shapes hold. No tier-0/1/2 answer changes |
| M-2 | Slip | Head sites in the requalifier (§3.1, §3.2): H1 to H5, `family_split` pins, counters | WP-373, WP-374, M-1 | tests from p1, p2, p6a, p6b as fixtures (every proof line a permanent test); lib/Support curve unchanged or better, wrong 0; on the closure `macro_pin_none` is 0 for `X86TargetParser.def` |
| C-1 | checkpoint | Closure run, apply, build, run SupportTests in both images (harness of -102) | M-2 | the plan is refusal-free and the test results are identical, or the next blocker is named with its site list |

Critical path: WP-369 -> WP-373 -> M-1 -> M-2 -> C-1. KA and M-0 run beside it
from today; M-1 can be written against WP-369's branch before it lands. Two new
Slip packages and one Kiln acceptance package stand between the in-flight work
and the proof. Nothing on this path needs Kiln design.

Second wave (lib/IR; none of it blocks C-1):

| # | Owner | Package | Depends on | Done means |
|---|---|---|---|---|
| KM-4 | Kiln | Carried fates | none | record, `check_fates` covers it, cases for plain, pasted-first, stringized, empty, forwarded |
| M-3 | Slip | Carrier sites (§3.3) and their obligations | M-2, KM-4 | p5 as fixtures; lib/IR `pasted` 56 and `DEFINE_GETIMPL_LOOKUP` 26 written or refused with a named cause |
| KM-3 | Kiln | Placement certificates | none | as designed 12-08 |
| M-4 | Slip | Declarative landings (C6) | KM-3, WP-373 | `DEFINE_TRANSPARENT_OPERAND_ACCESSORS` sites written or kept |
| M-5 | Slip | Second observer configuration (§6.1) | none | a run with two compilation databases folds both; `dropped_runs` printed |
| M-6 | Slip | Supplied edits (§2) | M-1 | a `pin none` site with a supplied edit plans, verifies by outcome and is listed |

Feasibility. Nothing on the SupportTests path is infeasible. Three things are
not known and are not macro questions: (1) the closure has never reached apply
or the clang judge, so its fallout is unseen; lib/Support alone has 2 units
verify-rejected and 1 indeterminate, all Kiln-owned; (2) `Chrono.cpp` is frozen
(RQ-1) and `gtest-all.cc` is outside observation (Kiln `ROUTES_COMPLETE` gap):
both still have to compile against edited headers; (3) no test in
`unittests/Support` compares a string that spells `llvm::` (checked by grep:
`TypeNameTest.cpp` matches suffixes only), so identical results are expected,
but typed-test parameter names printed by gtest will read `mason::`, which the
harness must compare by test id and outcome, not by log text.

## 6. Adjacent classes found by the census (not `##`, not `.def`)

### 6.1 Dropped text (class E)

`assert(e)` under `NDEBUG` and `LLVM_DEBUG(e)` deliver nothing: Kiln's fate is
`Dropped`, there is no row, no edit and nothing for verify to see. The Release
image is correct and proven; an assertions-on build of the after-image can fail
to compile wherever `e` spells the old root (26 lines in the closure
directories) or needs a new qualifier. This is the configuration problem, not a
macro problem: the cure is a second observer per unit (the same file under an
assertions-on command line), which the fold already supports as another
observer of the same bytes. M-5. Until then every run prints `dropped_runs`
(owned argument text that no observer delivered), as `stringize_only_runs` does.

### 6.2 Generated includes (class G)

`IntrinsicImpl.inc` (8638 `rebuilt` sites on lib/IR) and `Attributes.inc` are
written by tblgen at build time. Slip must not edit them and does not. Their
names are spelled by string literals inside the tblgen backends. A whole-LLVM
migration needs the generators changed (by hand, or their output re-surveyed
after a generator edit) and is the next unproven area after macros. It does not
touch the SupportTests proof (`min-tblgen` output there carries no old-root
spellings that a mover needs, P).

## 7. Decisions, in one place

1. Split names are edited at the written qualifier (head sites); the anchor is
   never rewritten. Classification changes from "the whole name is editable" to
   "the head is editable".
2. Head and carrier edits are always rooted.
3. X-macro lists are not edited; each definition is its own site set.
4. Verify gets `HeadObligation` with per-ident keys; strict on disagreement.
5. No alias, no using-directive bridge. Pins are the automatic fallback,
   supplied edits the manual one.
6. Kiln: acceptance cases and the KM-5 accessor now (KA), KM-4 new for the second wave,
   KM-3 as designed. No fix-up or second reader in Slip.
7. The curve prints macro-held entities from now on.
