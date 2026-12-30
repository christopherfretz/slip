# UNREVIEWED E2 — small programs

UNREVIEWED merge `26eb61c85c0ff0667cfe7e80719f633703a87b21`, Kiln `6aade788819d7e9e2cf45f2f580e92d12b118a01`.

UNREVIEWED — Each case has one reader, `src/a.cpp`. GNU++23, g++ 13.3, closed world, judged control, `legacy` to `acme`, `--outcome-digest only`, no compiler comparison.

UNREVIEWED — Each entry gives the exact conflict message and every listed unknown row’s reason verbatim. Locations use the path relative to the program root. The tool embeds an absolute path in unnamed class names, shown here as `src/a.cpp`.

## UNREVIEWED — Unnamed class

UNREVIEWED source — `namespace legacy { static struct { int a; int b; } table[4]; void f() { table[0].a = 1; } }`

UNREVIEWED source — `int main() { legacy::f(); }`

UNREVIEWED — `src/a.cpp` digest `unknown`, 1 equal and 3 unknown live rows. No patch.

UNREVIEWED — ``the outcome digest is unknown: 3 live row(s) are not equal, first function `legacy::f()` unknown: source: RefersToUnkeyable(UnnamedClass)``

UNREVIEWED — function `legacy::f()`, byte 66, `unknown` — `"reason": "source: RefersToUnkeyable(UnnamedClass)",`

UNREVIEWED — class `legacy::(unnamed struct at src/a.cpp:1:27)`, byte 26, `unknown` — `"reason": "source: Unkeyable(UnnamedClass)",`

UNREVIEWED — class `acme::(unnamed struct at src/a.cpp:1:25)`, byte 24, `unknown` — `"reason": "image: Unkeyable(UnnamedClass)",`

## UNREVIEWED — Internal linkage

UNREVIEWED source — `namespace legacy { struct Sem { int bits; }; static constexpr Sem sem = {8}; template <const Sem &S> int width() { return S.bits; } int use() { return width<sem>(); } }`

UNREVIEWED source — `int main() { return legacy::use() - 8; }`

UNREVIEWED — `src/a.cpp` digest `unknown`, 3 equal and 3 unknown live rows. No patch.

UNREVIEWED — ``the outcome digest is unknown: 3 live row(s) are not equal, first function `legacy::use()` unknown: source: RefersToUnkeyable(Unsupported)``

UNREVIEWED — function `legacy::use()`, byte 136, `unknown` — `"reason": "source: RefersToUnkeyable(Unsupported)",`

UNREVIEWED — function `legacy::width<legacy::sem>()`, byte 105, `unknown` — `"reason": "source: Unkeyable(Unsupported)",`

UNREVIEWED — function `acme::width<acme::sem>()`, byte 103, `unknown` — `"reason": "image: Unkeyable(Unsupported)",`

## UNREVIEWED — Inline variable

UNREVIEWED source — `namespace legacy { struct Sem { int bits; }; inline constexpr Sem sem = {8}; template <const Sem &S> int width() { return S.bits; } int use() { return width<sem>(); } }`

UNREVIEWED source — `int main() { return legacy::use() - 8; }`

UNREVIEWED — `src/a.cpp` digest `equal`, 5 equal and 0 unknown live rows. Published all four moves.

UNREVIEWED — The template still takes a reference in the inline case. Replacing only `static` with `inline` removes the unknowns in this pair.
