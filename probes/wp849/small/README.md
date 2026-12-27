# The two largest causes of the run, made small

Every figure and run here: clang++ 19.1.7, C++17, libstdc++ 14.2.0-19, x86_64, closed world, tool `4fc755bada57`, front end `98e0a8b98a8b`, `c++filt` of binutils 2.44, `SLIP_TRIAL_REACH_HOLDS=1` unless "off". The migration is `legacy` to `acme`; `dep/` is read-only, `own/` is owned. "Stays" is by policy. No code was changed.

## In short

- **Cause 1 (411 entities) reproduces in 12 lines, 2 files.** `c++filt` does not read the constructor's symbol. The judge then has to rename it in the mangled text, and `Moved::mangled` has no answer in two cases: the class moves and the symbol also names the destination; or the class stays and the symbol also holds the last word of something that moved.
- **Cause 2 (55 entities) reproduces in 20 lines, 3 files, and there it is a cost of the reach rule**: the rule keeps a function, the enumeration in its body moves, and a use that is written by pasting (`OMPC_##Name`) is not respelled. With the switch off the same program is published.

## (a) Cause 1: which forms are held

`pair`: `std::pair<legacy::S, X::T> get() { return {}; }`. `unique`: a `std::unique_ptr<X::Base>` made from a `std::unique_ptr<legacy::D>`. `X` is the destination `acme` or a namespace `third`. "using": `legacy` also has `using X::T;`, which moves (as `clang` has `using llvm::StringRef;` in `clang/Basic/LLVM.h:73`).

| program | the class | the other type is in | database `-O0` |
|---|---|---|---|
| `pair-moves-dest` | moves | destination | **held**, first symbol P1 |
| `pair-moves-third` | moves | third | released, 2 of 2 moved |
| `pair-stays-dest` | stays | destination | released, 1 of 2 |
| `pair-stays-third` | stays | third | released, 1 of 2 |
| `pair-stays-dest-using` | stays | destination, using | **held**, first symbol P1 |
| `pair-stays-third-using` | stays | third, using | **held**, first symbol P2 |
| `unique-moves-dest` | moves | destination | **held**, first symbol U |
| `unique-moves-third` | moves | third | released, 2 of 2 |
| `unique-stays-dest` | stays | destination | released, 1 of 2 |

```
P1  _ZNSt4pairIN6legacy1SEN4acme1TEEC2IS1_S3_TnNSt9enable_ifIXsr6__and_ISt37__is_implicitly_default_constructibleIT_ES7_IT0_EEE5valueEbE4typeELb1EEEv{C2}
P2  the same with 5third1T for 4acme1T
U   _ZNSt5tupleIJPN4acme4BaseESt14default_deleteIS1_EEEC2IRS2_S3_IN6legacy1DEETnNSt9enable_ifIXclsr4_TCCIXntcl14__is_alloc_argIT_EEEEE29__is_implicitly_constructibleISC_T0_EEEbE4typeELb1EEEOSC_OSD_{C2}
```

`{C2}` is the judge's mark of the constructor's kind.

**What differs from the tree.** With `-O3` in the database, as in the tree, all nine are published: clang copies these constructors into their callers and emits no symbol. In the tree the words come from the judge's second compile, without optimisation, which it makes only when a stringized argument changed (`judge.rs`, `one`). I tried three small programs to reach that second compile at `-O3` and none did. Both compiles go through the same `compare`, so the database has `-O0` here. The tree's line begins with `without optimisation`, the small one with `what the compiler emits cannot be compared`.

## (b) Which step has no answer

**The name is not demangled, and the rename in the mangled text is then not exact.** It is not that an entity is missing in the map.

1. `c++filt` gives both symbols back as they are. `llvm-cxxfilt` 19 reads both. With the part `TnNSt9enable_if...4typeE` taken out, `c++filt` reads P1; so for P1 it is this part (a non-type template parameter whose type is written out). The judge does not use `llvm-cxxfilt` on purpose: it prints one name for two different functions (`APART` and `tells_apart` in `crates/slip_cli/src/emitted/judge.rs`).
2. `Moved::rename` sends what begins with `_Z` to `Moved::mangled` (`crates/slip_cli/src/emitted/names.rs`). It finds the root `6legacy`, reads the name behind it and looks up `legacy::S` / `legacy::D`. **The map has that entity and answers.** Then the rest of the symbol is searched for text that makes a textual rename unsafe:
   - **The class moves** (`pair-moves-dest`, `unique-moves-dest`): the rest holds `4acme`, the last word of the destination (`doubtful`, line 528). The doubt is right: the compiler shortens a second `acme`, so the new symbol is not the old one with the name replaced.
   - **The class stays** (`pair-stays-*-using`): the symbol has shortened names (`S1_`) and the rest holds `1T`, the last word of `legacy::T`, a using-declaration that moved (line 524). Here the doubt is not needed: the symbol is the same before and after.
3. The symbol goes to `unknown`. `compare` (`crates/slip_cli/src/emitted/compare.rs`) takes a doubtful name that begins with `_Z` as unknown at once (line 388) and prints `the entity map does not tell whether it moved` (line 416).

The symbols in full. "After" is from the published patch of the same program at `-O3`, compiled with `-O0`:

```
pair-moves-dest
  before  _ZNSt4pairIN6legacy1SEN4acme1TEEC2IS1_S3_TnNSt9enable_ifIXsr6__and_ISt37__is_implicitly_default_constructibleIT_ES7_IT0_EEE5valueEbE4typeELb1EEEv
  after   _ZNSt4pairIN4acme1SENS0_1TEEC2IS1_S2_TnNSt9enable_ifIXsr6__and_ISt37__is_implicitly_default_constructibleIT_ES6_IT0_EEE5valueEbE4typeELb1EEEv
unique-moves-dest
  before  _ZNSt5tupleIJPN4acme4BaseESt14default_deleteIS1_EEEC2IRS2_S3_IN6legacy1DEETnNSt9enable_ifIXclsr4_TCCIXntcl14__is_alloc_argIT_EEEEE29__is_implicitly_constructibleISC_T0_EEEbE4typeELb1EEEOSC_OSD_
  after   _ZNSt5tupleIJPN4acme4BaseESt14default_deleteIS1_EEEC2IRS2_S3_INS0_1DEETnNSt9enable_ifIXclsr4_TCCIXntcl14__is_alloc_argIT_EEEEE29__is_implicitly_constructibleISB_T0_EEEbE4typeELb1EEEOSB_OSC_
pair-stays-dest-using
  before and after the same: P1 without its mark
```

**The two readers of the tree take one path each.** From the lists of stayers in the store of the 104-unit run, plan 7 (judgment 16):

| reader | the class at plan 7 | what else is in the symbol | path |
|---|---|---|---|
| `SourceManagerTest.cpp` | `clang::SourceLocation` stays | `9StringRef`; `clang::StringRef` (the using-declaration) moves | the class stays |
| `DiagnosticTest.cpp` | `clang::DiagnosticError` moves | `4llvm`, the destination | the class moves |

This is read from the lists and the code; the judge was not run again on the two readers. It keeps only the first symbol of a reader, so more of them may stand behind these two.

## (c) Cause 2: an enumerator named by pasting

`paste-qualified`: `legacy::Opts` stays; `legacy::parse(const char *, const Opts &)` uses the enumerators of `legacy::Kind` as `OMPC_##Name`, from a `.def` file that is included twice. `written-qualified` is the same with the names written out.

| program | switch on | switch off |
|---|---|---|
| `paste-qualified` | **0 of 4 moved**: `parse` held by `reach`, then all of `main.cpp` for `use of undeclared identifier 'OMPC_one'` | published, 3 of 4 |
| `written-qualified` | published, 2 of 4 (`parse` held by `reach`) | published, 3 of 4 |

- First error: `use of undeclared identifier 'OMPC_one'`, the tree's words. It needs both: a function that stays without its enumeration, and the pasted name. With the names written out the tool respells them.
- The tree fits this. `OpenMPKinds.cpp:38` is in the body of `getOpenMPSimpleClauseType`, which the rule holds from plan 8 on (found only through `LangOptions`). The error is first seen in the judgments of plan 8. `OpenMPScheduleClauseKind` moves until plan 11 holds it. In run A neither of the two was held, and the error did not come up.
- `paste-all-moves` (no policy): published, 4 of 4.
- `paste-opts-stays` calls `parse` unqualified. It ends at 0 of 4 with the switch on and off: `parse` is held by `lookup_apart` in both. With the switch on, the rule does not see `parse`, which fits `../run/missed-by-the-rule.md` (the use is in the file of the declaration).

## Files and commands

`programs/<name>/`, `runs/<name>.<O0|O3|on|off>.log`; `on` and `off` are at `-O3`. The commands are in `one.sh`: `one.sh PROGRAM OUT -O0` for table (a), `one.sh PROGRAM OUT` and `REACH=0 one.sh PROGRAM OUT` for table (c). A log gives the symbols of clang's `-O0` text before and after, whatever the database says.
