# Cause 2 made small: a local array's label that `c++filt` does not read

Conditions of every figure and run here: clang++ 19.1.7, C++17, clang level 19 from the database, libstdc++ 14.2.0-19, x86_64, closed world. Tool `b2ec22a973c5`. `c++filt` of binutils 2.44, which the judge calls.

**In short.** The label is `<function symbol>.CCs`. `c++filt` reads what follows the dot only if it looks like the suffix of a cloned function, which is lower case; `.CCs` has capitals, so the whole symbol stays mangled. The judge then renames it in the mangled text, and that has an answer only when everything the symbol names is on one side. In an image where the function and a type of its parameters are on different sides it has none.

## Step 1: the symbols of `Targets.cpp`

`targets-symbols.tsv`: **1 symbol at judgment 26 and 1 at judgment 28, the same one; 1 of 1 has the form `<function symbol>.<local name>`.** The reader has 1,291 symbols.

| judgment | `addCygMingDefines` | `LangOptions` | `MacroBuilder` |
|---|---|---|---|
| 26 | moved | stayed | moved |
| 28 | stayed | stayed | moved |

- The tool keeps only the first such symbol. The list is from a small program outside this branch that calls the judge's own `names.rs`, `asm.rs` and `compare.rs`, unchanged, on the emitted text of the source and of the stored image. Its map comes from the store's facts and lists of kept keys. It gives the recorded verdict for `Targets.cpp` at both judgments, and `Equal` for `SourceManager.cpp` and `X86.cpp`, as the run did.
- **Nothing else is hidden behind it**: with `.CCs` written `.ccs` in both texts, the same program answers `Equal` for `Targets.cpp` at both judgments.
- In the 104 units, unchanged source, five labels of this form are not read: `CCs`, and four in the bodies of tests (`LineOffsetMappingTest.cpp`: `Offsets`; `SarifTest.cpp`: `HeaderNames`, `HeaderTexts.rel`, `Importances`). The four have no `clang` in their symbol, so the judge leaves them alone.

## Step 2: the hand programs

The migration is `legacy` to `acme`; everything is owned. The function is `legacy::targets::add(const legacy::Opts &, legacy::Builder &)`; "stays" is by policy. The loop calls `builder.define(CC)` 24 times. With 1 to 16 calls, clang unrolls the loop at `-O3` and emits no constant (tried with 1, 4, 8, 12, 16 and 24, and 20 elements with 1 call).

**The label is private (`.L__const.<function symbol>.CCs`), so `nm` on the object never shows it.** It is read from the assembly (`-S`), as the judge does; the table gives it without `.L__const.`.

`F` is `_ZN6legacy7targets3addERKNS_4OptsERNS_7BuilderE`, `R` the same at the root, `_ZN6legacy3addERKNS_4OptsERNS_7BuilderE`.

| variant | image | symbol before | symbol after | the run's end | the judge's line for `add.cpp` |
|---|---|---|---|---|---|
| `base` | all moves | `F.CCs` | `_ZN4acme7targets3addERKNS_4OptsERNS_7BuilderE.CCs` | published, 3 of 3 moved | none, confirmed |
| (a) `a-root` | all moves | `R.CCs` | `_ZN4acme3addERKNS_4OptsERNS_7BuilderE.CCs` | published, 3 of 3 | none, confirmed |
| (b) `b-stays` | function stays | `F.CCs` | no patch | **nothing to publish, 0 of 3** | **`the entity map does not tell whether it moved`, first at `F.CCs`; price 2** |
| (c) `c-static-const` | all moves | `_ZZN6legacy7targets3add...EE3CCs` | `_ZZN4acme7targets3add...EE3CCs` | published, 3 of 3 | none, confirmed |
| (d) `d-static-int` | all moves | `_ZZN6legacy7targets3add...EE7counter` | `_ZZN4acme7targets3add...EE7counter` | published, 3 of 3 | none, confirmed |

All of the brief's variants were reached. **`base` does not give the tree's line; (b) does, word for word.** So (a), (c) and (d) as asked say nothing about the refusal, and I added the mixed images:

| added | image | symbol before | symbol after | the run's end | the judge's line for `add.cpp` |
|---|---|---|---|---|---|
| `a-root-stays` | function stays | `R.CCs` | no patch | **nothing to publish, 0 of 3** | **the same line, first at `R.CCs`; price 2** |
| `e-builder-stays` | `Builder` stays, as `LangOptions` at judgment 26 | `F.CCs` | no patch | **nothing to publish, 0 of 3** | **the same line, first at `F.CCs`; price 2** |
| `c-static-const-stays` | function stays | `_ZZN6legacy7targets3add...EE3CCs` | `_ZZN6legacy7targets3addERKN4acme4OptsERNS1_7BuilderEE3CCs` | published, 2 of 3 | none, confirmed |
| `d-static-int-stays` | function stays | `_ZZN6legacy7targets3add...EE7counter` | `_ZZN6legacy7targets3addERKN4acme4OptsERNS1_7BuilderEE7counter` | published, 2 of 3 | none, confirmed |
| `f-lower-case-stays` | function stays, array named `names` | `F.names` | `_ZN6legacy7targets3addERKN4acme4OptsERNS1_7BuilderE.names` | **published, 2 of 3** | none, confirmed |

`b-stays` and `f-lower-case-stays` differ in the name of the local array and in nothing else. Each published program returns the same value before and after the patch.

## Why the judge has no answer

`Moved::mangled` in `crates/slip_cli/src/emitted/names.rs`: a symbol still mangled after `c++filt` is renamed only if all it names is on one side, because `NS_` for `legacy` can hide a name that took the other side. `compare` in `crates/slip_cli/src/emitted/compare.rs` then takes a doubtful symbol that begins with `_Z` as unknown at once, although this one is a local label that could be compared by its contents.

## The command

`one.sh VARIANT OUT` (with `STANDIN` and `RECIPE_DIR` set as `../scripts/README.md` says) makes the database, runs the tool and prints the symbols and values:

```
SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none slip migrate run --db cdb.json --from legacy --to acme \
  --owned own --closed-world --placement-assumptions --judged-control --judge-rounds 40 --max-rounds 12 \
  [--policy policy] --relative-to "$PWD" --store st --patch p --summary q.json
```

Each unit compiles with `/usr/bin/clang++-19 -Iown -O3 -std=c++17 -c`. The tool's flags are the stand-in's; of its compile flags only `-O3` and `-std=c++17` are used.

Files: `programs/<variant>/`, `runs/<variant>.log` (the tool's output), `runs/<variant>.symbols.txt`.
