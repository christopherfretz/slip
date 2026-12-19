# A staying member of a nominated namespace that the directive samples miss

Slip's U1 rule (`spec/migrate.md` §2.2) retargets a translation-unit
`using namespace N;` to the new root when Kiln's directive witnesses are exact
and all of them move, and the movers' view precedes the directive: a moving
member of `N` declared before it, directly in `N` or nested below it (WP-266,
WP-269). A retarget drops the nomination of `N`'s staying part. When the unit
also declares a staying member of `N`, verify reports `removed <using_directive
N>` / `added <using_directive acme (the part the rule moves)>`, and the run's
publication gate rejects the image.

Slip reads "does this unit declare a staying member of `N`?" from samples of
`N`'s members, built from Kiln's records and cut at 8 keys: one before the
directive (direct members, and members below `N`) and one after it. Where a
sample is cut, the rule falls back to a corpus-wide answer: does any unit
declare a staying member in or below `N`? That is sound, but coarse: one
stayer anywhere under `N` refuses the directive in every unit whose sample is
cut, including units that declare no stayer.

The two shapes here are the ones the samples must not miss (each is also a
permanent negative test in `crates/slip_refactor/tests/relocate_render.rs` on
main):

- `late/`: the stayer `legacy::sys::stays` is declared *after* the directive
  (`wp320_a_nested_stayer_declared_later_keeps_the_refusal`).
- `limit/`: the stayer is declared before the directive, but past the 8-key
  cut of the nested sample, which eight movers of `legacy::sys2` fill
  (`wp320_directive_cannot_use_a_stayer_beyond_the_nested_sample`).

Neither stayer is found by any lookup through the directive, so Kiln's
witnesses are exact and all-moving, and they cannot tell these units apart
from sound ones.

## The Kiln question

Per translation unit and nominee `N`, given the move plan's stay set (the
staying unit keys): is any declaration of a staying member of `N` (in `N` or
below it) present in the unit, before or after the directive? The answer must
be complete, with no sample cut. Alternatively, Kiln could give the complete
set of `N`'s member keys declared in the unit, for Slip to intersect with its
stay set.

Expected answers:

- `late/use.cpp`, `N = legacy`: yes (`legacy::sys::stays`, after the directive).
- `limit/use.cpp`, `N = legacy`: yes (`legacy::sys::stays`, before it, the 9th
  nested member).
- LLVM `MicrosoftDemangleNodes.cpp`, `N = llvm`, under `llvm-stay.policy`
  (`llvm::ItaniumPartialDemangler` stays, declared in `Demangle.h`): no. The
  unit does not include `Demangle.h`; its directive samples are cut (more than
  eight keys), and every member it declares moves.

## Run

Use a release `slip` built at the commit under test, and clang 19:

```sh
SLIP=<slip> CLANG=<clang++-19> OUT=<empty dir> ./run.sh late
SLIP=<slip> CLANG=<clang++-19> OUT=<empty dir> ./run.sh limit
SLIP=<slip> CLANG=<clang++-19> OUT=<empty dir> LLVM_SRC=<llvm-project 19.1.7> ./run.sh llvm
SLIP=<slip> CLANG=<clang++-19> OUT=<empty dir> LLVM_SRC=<llvm-project 19.1.7> ./run.sh llvm-stay
```

`llvm-files.txt` lists the 14 LLVM files the `llvm` runs copy (six translation
units and the eight headers they include); no LLVM source is in this
directory.

## Results

Slip main at `aa9bf8b043` (WP-266's before- and after-samples) merged with the
WP-269 branch, at Kiln `6025a897b`:

- `late`: round 1 refuses the directive (`directive_visibility_unknown`, from
  the after-sample); the run keeps everything in place.
- `limit`: round 1 refuses the directive (the nested sample is cut and a
  stayer is declared below `legacy`); round 2 pairs it
  (`using namespace legacy; namespace acme { } using namespace ::acme;`).
- `llvm` (empty stay policy): one round, refusal-free, all 262 units move, and
  `using namespace llvm;` in `MicrosoftDemangleNodes.cpp` becomes
  `using namespace mason;`.
- `llvm-stay`: round 2 refuses that directive (`directive_visibility_unknown`,
  30 pins) on the corpus-wide answer, though the unit declares no stayer.
  The run ends after 3 rounds with 30 units moved and 232 staying.
