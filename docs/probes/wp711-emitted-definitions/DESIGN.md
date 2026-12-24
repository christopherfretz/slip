# WP-711: what a unit emits, compared from the front end's own record. Design

F10 and F11 name the two known-wrong families this design starts from: F10, a
friend that one image alone defines, named only by a block-scope declaration
in a templated body; F11, an assembler label or `section` on a block-scope
declaration in a template that one image instantiates before the definition.

**Scheme numbers (set by the plan of landings, not by this text): wherever this
design says scheme 6 read 13 (unit 1), wherever it says 7 read 14 (unit 2); the
older store in the tests is whatever main has when the unit lands.**

2026-12-23. Design decision. Nothing of Slip or Kiln was built. Compiler facts
are marked **[compiled]** (aarch64 Linux, `-O0` unless said, C++17; g++ 13.3.0,
g++ 14.2.0, clang 19.1.7; programs in §8) or **[read]**. Not compiled: x86_64,
GCC 16.1, clang 22.

## 0. Decision

1. **One record, from Kiln: the unit's symbol table as the tree knows it.** One
   entry per definition, per declaration the unit odr-uses and does not define,
   and per declaration that carries the redeclaration bit (§2). Slip reads it
   and decides nothing about linkage, emission, attributes or names.
2. **Slip pairs entries by its own mapped key, never by a symbol string and
   never by Kiln's redeclaration chain.** All entries whose declaration Slip
   keys to `K` are one row. Two declarations Kiln failed to join (WP-5883) land
   in one row, so a missing join cannot hide a difference. That is how F10 is
   covered without Slip joining anything.
3. **Three rules** (§3). R1: a row both images have must be equal. R2: a row
   one image has is a finding unless it is *plain*. R3: an attributed
   block-scope or friend redeclaration that an **instantiation** made refuses
   by its presence; one that is written is compared like any other field.
4. **The "used in this unit" fact is not needed.** Soundness comes from roots
   and presence (§1); `used` would only narrow R2. Kiln can drop it from
   WP-5890 step 1 (its `used` mark has open defects, WP-5878/5879/5880).
5. **Reuse verify step 3 and step 1b.** Rows are a new derived unit kind
   `emission`; R1 is `derived_changed`, R2 is flag bit 1 on that unit
   (`derived_only_*`), R3 is a second cause of `side_effect_unplaced`. No new
   finding kind or comparison step. Scheme 5 → 6. `emitted.rs` (every hand
   rule, WP-155's and WP-609's) is retired in the second unit.

## 1. The claim, challenged

Claim given to Kiln: "five classes are enough: if the class per definition, the
tree-level uses and the bodies are equal, lowering folds the same in both
images". Verdict: **true for the SET of symbols under one deterministic
compiler, with a simpler premise than stated; false for ORDER; not usable where
a compiler's answer depends on its instantiation schedule.**

*Why the set holds.* Let both images have (a) the same rows for every
definition that is emitted unconditionally (class `always`, or start-up work),
(b) for every key both images mention, a definition in both or in neither,
(c) equal bodies and classes as code generation reads them (verify's own
outcome claim). A definition emitted in B is reached from a root over
references in emitted bodies. The root is in A by (a); each next body is equal
by (c), so A refers to the same key; A defines it by (b), or it is an
instantiation that an evaluated use makes in A too. By induction it is emitted
in A. So **a one-sided `on use` definition without unconditional effects is not
in the object at all**: clang and g++ did not emit one in `unreach`
**[compiled]**; g++ `-O0` emits unreachable *internal* instantiations
(`intinst`, `t` symbols, gone at `-O2`) **[compiled]**, which nothing can
observe. Tree-level `used` is not in the argument.

*Where it fails.*
- **P1, order.** `order.cpp`: two instantiated members of one named section,
  requested in another order, same set of symbols: `__start_zork[0]` is 7 or 50
  (g++ 14, clang 19) **[compiled]**. Start-up order is the same shape
  (WP-609's `found_sets.txt`). No class says anything about order.
- **P2, reach depends on when.** `b2.cpp`: BOTH images instantiate
  `acme::g<S>`, whose body declares `extern int k __asm__("hook");`. Before the
  move the instantiation falls after `int k = 50;`, after the move a candidate's
  `decltype` asks for it earlier: clang 19 gives 7 then 50, g++ 13/14 7 and 7
  **[compiled]**. Equal sets of declarations, equal bodies; the answer depends
  on the compiler's schedule, which the front end's is not (WP-631, E2
  redesign).
- **P3, compilers instantiate different things.** `used.cpp`: a `used` static
  data member of a class template whose class alone is instantiated: g++ 13/14
  define it, clang 19 does not **[compiled]**. Under a clang model there is no
  definition to classify.

P1 goes to the start-up track (L1), P2 is R3, P3 is a Kiln entry (§2).

## 2. The record (A)

Asked of Kiln (WP-5890), one call per finished unit, at the observer's clang
level. **Every field is a closed enum; Slip matches without a default arm.**

| field | content |
|---|---|
| `decl` | the declaration the entry is about (for a definition, the defining one) |
| `holder` | for a local definition (static local, member of a local class, closure member): the nearest enclosing declaration that is not local; else none |
| `what` | function, variable, vtable group |
| `class` | `always(why)`, `on_use(why)`, `elsewhere(why)`, `no_symbol(why)`, `unknown(why)`: today's `Emission`, extended to variables |
| `name` | `mangled` (a function of the entity; no bytes) or `literal(bytes, why)`: C language linkage, asm label, other |
| `attrs` | the attributes the definition has for emission, as Kiln applies them: `section`, `weak`, `used`, `retain`, visibility, `gnu_inline`, `selectany`, `init_priority`, `constructor`/`destructor` with priority, `internal_linkage`, TLS model; kind and argument bytes |
| `start_up` | variables: the static-initialization fact (`spec/ast.md` §25: init none/constant/early/dynamic/not evaluated, destruction trivial/constant/registered) |
| `foreign` | the bit agreed with Kiln: each attributed block-scope or friend redeclaration of the entity: attribute kinds, and `written` / `templated_body` (a pattern) / `instantiation` |
| `identity` | `usable`, or `none(why)` |

Entries listed: every definition (locals too); every declaration without a
definition that the unit **odr-uses** (the object's undefined references);
every declaration with a non-empty `foreign`, also when Kiln joined it to
nothing. Declarations without a body that are neither are filtered, counted.
File-scope `asm` is not an emission row: it is a declared content-keyed unit
already (`spec/digest.md` §2.1), compared on both sides; Kiln's own entry for
it is ignored here and that is stated.

Two requests beyond what Kiln listed:
- The **odr-used, undefined** entries. Without them `f10b` passes: a strong,
  unattributed block-scope declaration in a templated body, a friend that one
  image alone defines, a definition in another file: 7 then 50 at `-O2` with
  g++ 13 and clang 19 **[compiled]**. No attribute, so no bit.
- `unknown(compilers_differ)` for a declaration an instantiation made that is
  `used` and whose pattern is defined, where the modelled compiler does not
  define it (P3). The list of such forms lives where the model lives.

**What Slip writes.** For each key `K` with an entry: one derived unit, key
kind `emission` (38), parent `K` (the precedent is `injected_friend`: a child
key that exists whether or not `K` has a unit of its own; the F10 entity has
none). A vtable group is a second unit under the class's key (name
`emission`, discriminator `vtable`). Group: the derived group of the entity's
origin file, as its resolved units. `K` is `Walk::key` of `decl`, mapped
(§3.4); a block-scope declaration keys to its namespace already. The stream:

```
row      := defined: 0|1, defs: sorted list<def>, undefined: 0|1 (written only when defined = 0),
            foreign: sorted list<(kinds, where)>, locals: sorted list<def>   (entries whose holder keys to K)
def      := what, class, name, attrs, start_up
```

An `elsewhere` entry beside a definition entry of the same key adds nothing
(`undefined` is written only without a definition): an unjoined twin is
absorbed. Entries with `identity: none`, or whose `decl`/`holder` Slip cannot
key, go to one unit-wide row `<emission>` under `root`: the sorted multiset of
their `def`s, plain ones left out and counted.

From unit 2 (§6), flag bit 1 is set on an emission unit that is **not plain**,
and on no other unit. Plain: `defined`, every `def` (locals included) is
`on_use`, `name: mangled`, `attrs` empty, `start_up` none/constant/early with
destruction trivial/constant, `foreign` empty. A row with `defined = 0` is
never marked; `unknown` is never plain. The predicate is comparison policy over
Kiln's fields: one table in `spec/verify.md`, one test per field.

Scheme: the first unit moves `scheme` to 6 (every derived group sum changes; a
scheme-5 image has no rows and must not read as "no difference"). The second
unit changes what bit 1 means and moves it to 7. Each has the test that an
older store ends closed.

## 3. The comparison (B)

- **R1, a row of both images.** Units differ → `derived_changed` on
  `K::<emission>` (step 3 as it is). Catches: F11 (the label or `section`
  appears in `foreign`, and in `name`/`attrs` if Kiln lets it reach); F10 (A
  `undefined`, B `defined`); a definition whose class, name source, attribute
  or start-up fact changes.
- **R2, a row of one image** (unit 2; until then today's mark). Bit 1 set →
  `derived_only_pre`/`_post` (step 3 as it is); plain or `defined = 0` → no
  finding, counted. Marked whatever the tree-level use is: conservative for
  g++, which emits what clang does not (P3, `intinst`).
- **R3, presence.** A row whose `foreign` has an entry with
  `where: instantiation`, in either image, in an observer that reads an edited
  file: one `side_effect_unplaced` (a unit shaped as `spec/digest.md` §2.1a,
  cause `effects/attribute-from-instantiation`, flag bit 4, step 1b). Reason:
  P2. This **changes the proposal agreed with Kiln**: "equal bit in both images
  ⇒ take Kiln's answer" is kept for `written` and `templated_body`, where the
  position is text and the same in both images and any compiler's reach rule
  (a use in the block included: that use is in a compared body) is a function
  of equal text; it is rejected for `instantiation`.
- **`unknown`.** Not plain, so one-sided is a finding. In both images with
  equal rows it is accepted: the same declaration under the same tree.
- **Names.** A renamed symbol is "the same definition" exactly when both rows
  have the same mapped key and `name: mangled`; Slip never reads the mangled
  string. A `literal` name is compared by bytes; the move does not change it.
  Not shown here: that a changed linkage name changes in every definition and
  reference of the closed world together. That is the parked linkage-identity
  package (WP-228), and **it consumes these same rows across readers**
  (each reader's defined and undefined keys, per image), with a name column
  added to this entry if it needs the text. One record, two joins: pre↔post
  per reader (here), reader↔reader per image (there).

**Cost on right programs, and how it is counted** (closure of `support`, 398
units, judged engine, against main's reference; no rule gates before its row
below is read):

| rule | what it can cost | counter read on the closure | expected |
|---|---|---|---|
| R1 | Kiln's odr-use too wide (an unevaluated use listed as `undefined` against a definition in the other image); an unjoined twin | `verify.emission.changed`, each reader and key named | 0 |
| R2 | a one-sided instantiation with start-up work or an attribute that the program cannot observe: today's cost of the mark, less its marks too many (constexpr-constructed classes) | `verify.derived.only_*.emitted` head vs main | ≤ main |
| R3 | any reader with an attributed block or friend redeclaration made by an instantiation | `digest.emission.foreign.instantiation` (readers, entities) | 0; if not 0, R3 ships as a counter and the readers are decided by name |
| `unknown` | none unless one-sided | `digest.emission.unknown`, `.unkeyed` | 2 of 304,000 (Kiln's count, a Kiln defect) |

**A known-wrong field of the record** (Kiln WP-5903, WP-5904, WP-5882: reach
of block and friend attributes, a lost `section`, a `constructor` priority).
Slip patches nothing. The comparison is differential: an answer wrong alike in
both images cancels, and R1 on `foreign` plus R3 fire wherever reach could
differ between them, without reading the field. Left as a stated limit: a
one-sided instantiation whose only non-plain fact is one Kiln loses (WP-5904's
two forms) is judged plain; one known-wrong program is pinned for it, named
with the Kiln package, and turns when the pin moves.

**GCC and clang.** Kiln models clang by level; rows of one observer are of one
command, so the level cancels. The three compilers disagree on every reach
case tried (§8: F11 clang only, `fr_w` g++ only, `fr_s` g++ 14 only, `fr_l` and
`nt_s` clang only) **[compiled]**. The design assumes of each only this: which
attributes reach a definition is a function of the entity's declarations in the
order the compiler meets them. For written declarations that order is the
text. For declarations an instantiation makes it is not, and R3 refuses.

## 4. Relation to what exists (C)

| piece | verdict |
|---|---|
| `emitted.rs` rules 1 to 5 (WP-155, on main), the "plainly constant" grammar, `digest.emitted.unplaced` | **retire** (unit 2): `attrs`, `class`, `start_up`, `holder` say it |
| WP-609 rules 6 and 7 and the mark on a collision (branch) | **do not extend; retire** with the above. Label = `name: literal`; "befriended" = R1's `defined`; a collision = two entries of one key in one row |
| WP-609's gate predicate (a derived row that says "changed" rejects), `recorded_part_differs` | **keep**; not emission. Its special case "indeterminate definition + mark" is no longer needed: the emission unit is determinate and one-sided |
| `injected.rs`, step 1b, `effects/injected-friend` (WP-631 E1) | **keep**. It is about where a friend becomes visible to lookup and constant evaluation, not about emission. It gains R3 as a sibling cause |
| start-up order: the request log (`start_up.rs`, WP-631 E2), its finding (WP-674), the `<order>` unit | **keep, separate**. This record gives the set; that one the order. Ask it to cover members of one named section too (P1) |
| C linkage across namespaces (WP-622) | **keep**; its text was not read (no document on main). It reads `name: literal(c_linkage)` from the row where it needs "two keys, one symbol" |
| linkage identity (WP-228) | **fold in as second consumer** of the rows (§3 Names) |
| `spec/verify.md` §8 "Emitted, per translation unit", `spec/digest.md` §11 "The mark" | rewritten on the record |

| existing test | held by |
|---|---|
| pitfall E24, `Tr<lib::X>::r` (`derived_only_pre`), `wrong-images/wp342/w2-forced-emission`, `derived_rows/one_image.txt` | R2, `start_up: dynamic` (the finding's unit is `…::<emission>`) |
| `wp609_gate`: `a_definition_of_one_image_that_the_program_finds_is_refused` | labels: R2 `name: literal`; friend and friend template: R1 `defined` (and step 1b) |
| `…_that_is_not_recorded_is_refused`, `a_definition_that_goes_and_is_not_recorded_is_refused` | R2 on the determinate emission unit |
| `an_unrecorded_definition…_that_nothing_can_miss_is_published`, `…_that_nothing_can_name_is_published` | plain, no finding |
| `a_local_member_with_a_label_marks_the_function_around_it`, `a_local_member_that_is_not_static_marks_too` | `holder` → `locals` of the row, R2 |
| `a_definition_of_one_image_is_refused_also_where_the_program_is_right` | R2 and R1: the stated cost, ten programs, unchanged |
| `the_judged_engine_refuses_a_definition_of_one_image` | R1, R2 under the engine |
| `wp631_friend.rs`, `verify/injected_friend*`, `rename/wp631.rs` | step 1b, unchanged |
| the mark's unit tests in `slip_digest` (rules 1 to 5, grammar) | one program per Kiln field kept as a row test; the grammar's tests go with the grammar |
| probe `zz_block_declaration` (F10 four forms, F11 two) | F10: R3 (`weak` in an instantiated body) and R1 (`undefined` → `defined`); F11: R1 on `foreign`, and R3 |

## 5. What it does not cover (D)

- **L1, order** inside a named section and at start-up (P1, `order.cpp`). Owned
  by the start-up track.
- **L2, a definition the modelled compiler does not make** (P3, `used.cpp`),
  until Kiln lists `unknown(compilers_differ)`. Pinned known-wrong under g++.
- **L3, a field Kiln has wrong** in a one-sided row (WP-5904), §3.
- **L4, text that names a symbol** (`alias` target, `asm` text, linker script,
  `dlsym`): the unchanged limit of `spec/verify.md` §8.
- **L5, entries without identity**: two non-plain ones with equal facts that
  swap are not seen (Kiln counts 2 such entries in 304,000).
- **L6, across readers**: whether a reader that only refers to a key still
  finds a definition elsewhere is the linkage-identity package's. By §1 a
  waived row is not in the object, so a loss needs a refused row first.
- **L7, other compilers and levels**: rows are clang's at the observer's level.
  g++-only emission beyond attribute reach, P3 and `intinst` was not searched.

## 6. Staging (E)

**Unit 0, before the Kiln record.** Tests only: the programs of §8 as fixtures
with their compiled exit values (g++ 13, clang 19), F10's four forms, F11's
two, `b2` and `f10b` pinned as *published, known wrong* by name, each naming
the unit that turns it. No product code.

**Unit 1, needs WP-5890 step 1 (entries, `class`, `name`, `foreign`, identity)
and the gate predicate of WP-609.** Rows, R1, R3, scheme 6, counters. `attrs`
and `start_up` are written if Kiln has them, else left for unit 2. Turns F10,
F11, `b2`, `f10b` to "published by no mode". `emitted.rs` untouched.

**Unit 2, needs `attrs`, `start_up`, `holder`.** Bit 1 from the row; delete
`emitted.rs`; scheme 7. Turning on the static-initialization facts writes
`VarData::eval` for more variables (`spec/ast.md` §25.2), which the `value`
units read: either Kiln gives the fact without that write, or the change to
those units is measured and stated in this unit.

Later: `unknown(compilers_differ)` (L2); the name column and the reader↔reader
join (linkage identity).

**Bar for unit 1.** Blocking: every pinned program published by no mode at
C++17/20/23 and levels 19 and 22; its right twin still published (for R1 the
same text without the one-sided definition; for R3 the same declaration written
in an ordinary function: a twin that keeps the declaration in an instantiated
body is refused, which is R3's stated cost); mutants of §7 die; a scheme-5
store ends closed; lib-support slice and `support` closure under the engine against
main's reference: wrong 0, and the patch equal or every lost mover named with
its row; the four counters of §3 reported. Not blocking, reported: verify CPU
head vs main per step (expect the walk + a few ms per unit; rows per unit are
about the object's symbol count, ~14,000 on LLVM units by Kiln's figures), shard
size, group sums that now differ where they did not.

## 7. Instructions (F)

### Implementer (unit 1)

1. Read the emission record once per finished unit, at the observer's clang
   level, through one function in the front-end binding crate. Slip code
   matches every enum without a default arm. *Done: a new variant in the front
   end fails Slip's build.*
2. Key each entry: the mapped key of `decl`; of `holder` for a local. Never
   read a redeclaration chain, a linkage name or an attribute list of the tree
   to decide a row. An entry that cannot be keyed, or says `identity: none`,
   goes to the unit-wide row. *Done: a test where the front end leaves two
   declarations of one entity unjoined gives one row holding both.*
3. Write one derived unit per key, key kind `emission`, child of the entity's
   key, with the row stream given with this brief (sorted, no arena order). A
   definition entry absorbs an undefined entry of the same key. *Done:
   `spec/digest.md` has the unit and stream; determinism test over shuffled
   declaration order; the unit exists for an entity that has no unit of its
   own.*
4. For a row with a `foreign` entry made by an instantiation, write the
   presence unit (as the injected-friend unit: `tu` group, indeterminate, flag
   bit 4, cause `effects/attribute-from-instantiation`). *Done: step 1b reports
   one `side_effect_unplaced` per entity; an observer that reads no edited file
   has none.*
5. Move `scheme` to 6. *Done: a store written under 5 is refused and the image
   digested again; test.*
6. Counters: `digest.emission.entries`, `.rows`, `.unkeyed`, `.unknown`,
   `.filtered`, `.foreign.written`, `.foreign.templated`,
   `.foreign.instantiation`; `verify.emission.changed`, `.only_plain`.
   *Done: present on every verdict; documented.*
7. Tests, permanent, not `zz`: the four friend forms and two label/section
   forms of the review probe, `b2`, `f10b`, each with a right twin (for the
   presence rule: the same declaration written in an ordinary function), in
   every mode and under the engine, C++17/20/23, levels 19 and 22; compiled exit
   values asserted where the compilers are installed. Row tests: one program
   per `class`, per `name` source, per `foreign` place. *Done: each wrong
   program is published by no mode; each twin is.*
8. Do not change `emitted.rs` or what flag bit 1 means. Do not add a refusal
   at plan time. A fact the record lacks or has wrong is a request to the front
   end with a program, and a pinned known-wrong test here, never a rule in
   Slip. *Done: the handback lists every such request.*
9. Measure: lib-support slice and the `support` closure under the engine;
   moved, wrong, the patch against main's; the counters of step 6; verify CPU
   per step against main. *Done: figures in the handback, every lost mover
   named with its row.*

### Reviewer: what to attack

- **A second reader.** Any Slip code that reads attributes, linkage, storage,
  templates or redeclaration chains to decide what a row says, to decide
  "plain", or to repair a front-end answer. Finding class: fix-up
  infrastructure; name the front-end request it implies.
- **Pairing.** Build programs where two declarations of one entity are not
  joined by the front end (block scope in a template, a friend after a block
  declaration, a friend before it, a local class's friend) and where two
  entities share a key (a collision). The row must hold both; no difference may
  vanish; no row may be order-dependent. Try entities with no unit of their
  own, C language linkage in two namespaces, an unnamed namespace, a member of
  a local class, a lambda in a variable's initialiser.
- **Presence against difference.** For each attribute kind (label, `section`,
  `weak`, visibility, `used`) and each place (plain block, templated body not
  instantiated, instantiated body, friend of an instantiated class, friend of
  an ordinary class): a wrong program where both images have the declaration
  and the instantiation only moves; a right twin. The first must be refused in
  every mode, the twin with a written declaration published.
- **Undefined entries.** A strong reference with no attribute to a function
  that one image alone defines by a friend, defined in another file as well:
  compile at `-O2`. Then the reverse: a use in an unevaluated operand must not
  make an `undefined` entry that refuses a right program.
- **Absorption.** A definition plus an unjoined undefined twin in both images
  must compare equal; the same in one image only must not.
- **Mutants that must die**: drop `foreign` from the stream; drop `name`; treat
  `undefined` as absent; skip the presence unit; key by the front end's first
  declaration instead of the entry's; sort by arena index; leave scheme at 5.
- **Old stores**: a scheme-5 image compared with a scheme-6 one must end
  closed, not equal.
- **Cost.** Measure head and main on the lib-support slice: moved, wrong, the
  patch byte for byte or every lost mover named with the row that refused it;
  `verify.emission.changed` and `digest.emission.foreign.instantiation` on real
  code, both expected 0, and any non-zero reader shown. CI cost head vs main
  per step and per test binary, CPU and wall.
- **Stated limits**: each stated limit has its pinned program; a limit without
  a program is a finding. A known-wrong program that the unit claims to turn
  must fail when the unit's rule is switched off.

## 8. Programs compiled (directory `programs/` beside this file)

| program | shape | g++ 13 | g++ 14 | clang 19 |
|---|---|---|---|---|
| `f11v`, `f11f`, `f11s` | label (variable, function), `section` (function) on a block declaration in a template that one image instantiates early; definition follows | 7 / 7 | 7 / 7 | 7 / **50** |
| same, instantiation deferred to the end of the unit | | 7 / 7 | 7 / 7 | 7 / 7 |
| `b2` | both images instantiate; only the moment moves | 7 / 7 | 7 / 7 | 7 / **50** |
| `f10` | friend defined by one image, named by a `weak` block declaration in a template | no link / 50 | no link / 50 | 7 / **50** |
| `f10b` (`-O2`) | the same, strong, defined in another file too | 7 / **50** | not run | 7 / **50** |
| `fr_w` | `weak` on a friend of an instantiated class, definition later | `T` / **`W`** | `T` / **`W`** | `T` / `T` |
| `fr_s`, `fr_l` | `section`, label on such a friend | 7/7, 7/7 | 7/**50**, 7/7 | 7/7, 7/**50** |
| `nt_s` | `section` on a plain block declaration | 7 | 7 | 50 |
| `dyn` | instantiated static member with a dynamic initialiser, asked for in an unevaluated operand | 7 / **50** | 7 / **50** | 7 / **50** |
| `used` | `used` function / static data member of a class template, class alone instantiated | both defined | both defined | function only |
| `unreach`, `intinst` | instantiation that nothing emitted reaches | external: none; internal: emitted at `-O0` | same | none |
| `order` | two members of one section, requested in swapped order | no link | 7 / **50** | 7 / **50** |

## 9. Rejected

- **The exact symbol set by lowering without an object**: sound for one
  compiler, but P2 and P3 differ by compiler all the same, and it costs a
  lowering per image per reader. Kiln's offer stands if R2 costs real code.
- **A table of its own with new finding kinds**: same information, plus a new
  comparison step, report rows and engine handling.
- **Rows inside the `definition` unit**: F10's entity has no unit.
- **Pairing by linkage name**: Slip would map mangled strings, a second mangler.
- **Comparing `used`**: not needed (§1); it would turn Kiln's open `used`
  defects into refusals of right programs.
- **Kiln's answer whenever the bit is equal**: unsound for a redeclaration an
  instantiation made (`b2`).
