# Destination-Opening Forced-Include Count (`lib-support-slice`, Engine)

Measures the effect of a read-only dependency that already opens the destination
namespace (`mason`) on the `lib-support-slice` target (`llvm` -> `mason`, 157
units, closed world, x86_64, C++17, clang level 19, libstdc++ 14) at Slip main
`22edb9cdadf943acfdffb3d858c4856c0558f635` (Kiln pin
`93c1f65b6392b0d61a0a34985214c20b509a14d5`).

## Header Variants (`headers/`)

- `c0.h` (control): `// forced include control`
- `c1.h` (control): `namespace slip_unrelated_count_ns { }`
- `v1.h`: `namespace mason { }`
- `v1b.h`: `namespace mason { struct slip_count_only_t { }; }`
- `v2.h`: `namespace mason { void slip_count_only(int); }`

## Reproduction Recipe

Patch a copy of `compile_commands.json` into a fresh proxy corpus directory
(adding `-include <header>` to every C++ command; the 9 `.c` and 4 `.S` commands
in the slice are left untouched), keeping the original corpus untouched:

```sh
python3 docs/probes/dest-opening-count/patch_db.py \
  --corpus-dir <CORPUS_DIR> \
  --out-corpus-dir <OUT_CORPUS_DIR> \
  --header <OUT_HEADERS_DIR>/v1.h

SLIP_CORPUS_DIR=<OUT_CORPUS_DIR> \
  cargo xtask corpus target run lib-support-slice \
    --judged-control --judge-rounds 40 --keep --verify-timeout 3600
```

Pass `--under-build` to `patch_db.py` for the `v1-build` placement (header copied
under `<OUT_CORPUS_DIR>/llvm/build/`, which is covered by `rebuilt = ["build"]`).
Without `--under-build`, the header lies outside both `src/` and `build/` and is
covered by none of `owned`, `readonly`, or `rebuilt` (truly read-only).

## Results (x86_64, C++17, clang level 19, libstdc++ 14, closed world, fresh store each)

Reference without forced include: `3,088/3,090` moved, tiers `17 / 129 / 11`,
`wrong=0`, `build=ok link=ok`, `final.patch` sha256
`0344d91e390bb05be1b6abbec0f9df55792807ff91d67c096cf7208f4a3bca6e` (`417,492` B).

| Run | Placement | Header | Moved | Tiers (V/VBO/U/Ref) | Wrong | Stop | Build/Link | Patch sha256 |
|---|---|---|---|---|---|---|---|---|
| C0 | outside `src/` & `build/` (truly read-only) | `c0.h` | `3088/3090` | `17/129/11/0` | `0` | `refusal_free` | `ok`/`ok` | `0344d91e390b...` (matches ref) |
| C1 | outside `src/` & `build/` (truly read-only) | `c1.h` | `3088/3090` | `17/129/11/0` | `0` | `refusal_free` | `ok`/`ok` | `0344d91e390b...` (matches ref) |
| M-V1 | outside `src/` & `build/` (truly read-only) | `v1.h` | `0/3090` | `0/0/26/131` | `0` | `rejected` | `not_built` | empty (`0` B) |
| M-V1b | outside `src/` & `build/` (truly read-only) | `v1b.h` | `0/3090` | `0/0/26/131` | `0` | `rejected` | `not_built` | empty (`0` B; 0 unit diffs vs M-V1) |
| M-V2 | outside `src/` & `build/` (truly read-only) | `v2.h` | `0/3090` | `0/0/26/131` | `0` | `rejected` | `not_built` | empty (`0` B; 0 unit diffs vs M-V1) |
| M-V1-build | under `build/` (`rebuilt = ["build"]`) | `v1.h` | `0/3090` | `0/0/9/148` | `0` | `rejected` | `not_built` | empty (`0` B; 17 unchanged C++ units become `refused: verify_rejected`) |

### Verbatim `target=` Lines

- **C0 (outside `src/` & `build/`, truly read-only):**
  `target=lib-support-slice commit=22edb9cdadf943acfdffb3d858c4856c0558f635 kiln_pin=93c1f65b6392b0d61a0a34985214c20b509a14d5 units=157 verified=17 vbo=129 unchanged=11 indet=0 verify_rejected=0 refused=0 frozen=0 broken=0 wrong=0 status=ok stop_reason=refusal_free rounds=1 site_ladders=true judge_rounds=2 old_spelling_aliases=true alias_count=0 movers=3088->3088 moved=100.0% moved_owned=99.9%(3088/3090) moved_written=99.9%(3701/3704) unobserved=18 unread_headers=97 pins=0 wraps=0 policy=0/0 witnesses=- kept=2/0/0 survey=66s plan=189s apply=4s coord=261s clang=19s verify=85s build=ok link=ok tests=- met=true wall=369s rss_sum=6.2G rss_max=0.9G closed_world=true assumptions=on(withheld 0 files, 1 macros)`
- **C1 (outside `src/` & `build/`, truly read-only):**
  `target=lib-support-slice commit=22edb9cdadf943acfdffb3d858c4856c0558f635 kiln_pin=93c1f65b6392b0d61a0a34985214c20b509a14d5 units=157 verified=17 vbo=129 unchanged=11 indet=0 verify_rejected=0 refused=0 frozen=0 broken=0 wrong=0 status=ok stop_reason=refusal_free rounds=1 site_ladders=true judge_rounds=2 old_spelling_aliases=true alias_count=0 movers=3088->3088 moved=100.0% moved_owned=99.9%(3088/3090) moved_written=99.9%(3701/3704) unobserved=18 unread_headers=97 pins=0 wraps=0 policy=0/0 witnesses=- kept=2/0/0 survey=121s plan=225s apply=4s coord=351s clang=14s verify=53s build=ok link=ok tests=- met=true wall=422s rss_sum=7.1G rss_max=0.9G closed_world=true assumptions=on(withheld 0 files, 1 macros)`
- **M-V1 (outside `src/` & `build/`, truly read-only):**
  `target=lib-support-slice commit=22edb9cdadf943acfdffb3d858c4856c0558f635 kiln_pin=93c1f65b6392b0d61a0a34985214c20b509a14d5 units=157 verified=0 vbo=0 unchanged=26 indet=0 verify_rejected=0 refused=131 frozen=0 broken=0 wrong=0 status=ok stop_reason=rejected rounds=1 site_ladders=true judge_rounds=2 old_spelling_aliases=true alias_count=0 movers=0->0 moved=- moved_owned=0.0%(0/3090) moved_written=0.0%(0/3704) unobserved=18 unread_headers=97 pins=0 wraps=0 policy=0/0 witnesses=- kept=- survey=59s plan=158s apply=0s coord=217s clang=0s verify=0s build=not_built link=not_built tests=- met=false wall=222s rss_sum=5.5G rss_max=1.2G closed_world=true assumptions=on(withheld 0 files, 1 macros)`
- **M-V1b (outside `src/` & `build/`, truly read-only):**
  `target=lib-support-slice commit=22edb9cdadf943acfdffb3d858c4856c0558f635 kiln_pin=93c1f65b6392b0d61a0a34985214c20b509a14d5 units=157 verified=0 vbo=0 unchanged=26 indet=0 verify_rejected=0 refused=131 frozen=0 broken=0 wrong=0 status=ok stop_reason=rejected rounds=1 site_ladders=true judge_rounds=2 old_spelling_aliases=true alias_count=0 movers=0->0 moved=- moved_owned=0.0%(0/3090) moved_written=0.0%(0/3704) unobserved=18 unread_headers=97 pins=0 wraps=0 policy=0/0 witnesses=- kept=- survey=111s plan=244s apply=0s coord=356s clang=0s verify=0s build=not_built link=not_built tests=- met=false wall=360s rss_sum=4.4G rss_max=1.2G closed_world=true assumptions=on(withheld 0 files, 1 macros)`
- **M-V2 (outside `src/` & `build/`, truly read-only):**
  `target=lib-support-slice commit=22edb9cdadf943acfdffb3d858c4856c0558f635 kiln_pin=93c1f65b6392b0d61a0a34985214c20b509a14d5 units=157 verified=0 vbo=0 unchanged=26 indet=0 verify_rejected=0 refused=131 frozen=0 broken=0 wrong=0 status=ok stop_reason=rejected rounds=1 site_ladders=true judge_rounds=2 old_spelling_aliases=true alias_count=0 movers=0->0 moved=- moved_owned=0.0%(0/3090) moved_written=0.0%(0/3704) unobserved=18 unread_headers=97 pins=0 wraps=0 policy=0/0 witnesses=- kept=- survey=46s plan=154s apply=0s coord=201s clang=0s verify=0s build=not_built link=not_built tests=- met=false wall=205s rss_sum=3.8G rss_max=1.2G closed_world=true assumptions=on(withheld 0 files, 1 macros)`
- **M-V1-build (under `build/`, covered by `rebuilt`):**
  `target=lib-support-slice commit=22edb9cdadf943acfdffb3d858c4856c0558f635 kiln_pin=93c1f65b6392b0d61a0a34985214c20b509a14d5 units=157 verified=0 vbo=0 unchanged=9 indet=0 verify_rejected=0 refused=148 frozen=0 broken=0 wrong=0 status=ok stop_reason=rejected rounds=1 site_ladders=true judge_rounds=2 old_spelling_aliases=true alias_count=0 movers=0->0 moved=- moved_owned=0.0%(0/3090) moved_written=0.0%(0/3704) unobserved=18 unread_headers=97 pins=0 wraps=0 policy=0/0 witnesses=- kept=- survey=85s plan=194s apply=0s coord=280s clang=0s verify=0s build=not_built link=not_built tests=- met=false wall=283s rss_sum=4.8G rss_max=1.2G closed_world=true assumptions=on(withheld 0 files, 1 macros)`

### M-V1 `publication.rejected` (16 Readers)

- `llvm/lib/Support/ScaledNumber.cpp`
- `llvm/lib/Support/BinaryStreamRef.cpp`
- `llvm/lib/Demangle/MicrosoftDemangleNodes.cpp`
- `llvm/lib/Support/APFixedPoint.cpp`
- `llvm/lib/Support/FloatingPointMode.cpp`
- `llvm/lib/Support/APFloat.cpp`
- `llvm/lib/Support/BinaryStreamWriter.cpp`
- `llvm/lib/Support/StringRef.cpp`
- `llvm/lib/Support/Z3Solver.cpp`
- `llvm/lib/Support/BinaryStreamReader.cpp`
- `llvm/lib/Demangle/DLangDemangle.cpp`
- `llvm/lib/Demangle/RustDemangle.cpp`
- `llvm/lib/Support/SpecialCaseList.cpp`
- `llvm/lib/Demangle/MicrosoftDemangle.cpp`
- `llvm/lib/Support/Regex.cpp`
- `llvm/lib/Demangle/ItaniumDemangle.cpp`

### M-V1 `causes.refused` (131 Units; Identical for M-V1b and M-V2)

- `declarator_placement_unknown`: 15
- `directive_visibility_unknown`: 4
- `include_split`: 3
- `macro_body`: 16
- `rq_unemitted`: 93

### M-V1-build `causes.refused` (148 Units)

- `declarator_placement_unknown`: 15
- `directive_visibility_unknown`: 4
- `include_split`: 3
- `macro_body`: 16
- `rq_unemitted`: 93
- `verify_rejected`: 17
