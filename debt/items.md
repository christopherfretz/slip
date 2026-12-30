# WP-999: texts that are false, one list text, one gate diagnostic (items)

Every item was found in review and accepted when its unit landed. Apart from D1 (the text of one
list item) and G1 (the gate), nothing here changes code: texts become true. If a text item turns
out to be false itself at `main`, leave it out and say so in the PR text, with what you saw.

Programs below use the move `legacy` -> `acme`. Unless an item says otherwise the run is
`slip migrate run --from legacy --to acme --closed-world --placement-assumptions --judged-control
--max-rounds 12 --unlisted-readonly --db DB --owned src --unobserved src --store S`, one database
entry `m.cpp`, at `gnu++23`.

## Texts

### T1. `spec/landed/migrate/WP-988.md`, section 4 (near lines 64 to 66)
Two sentences are false: "The other text moves." and "It now ends without a refusal" / "had this
end already". Replace the three sentences after "with `fold_error`." by:

> The fold no longer refuses it, and what the list ties together stays. Text in another root opening
> moves. In a judged run without `--back-out`, a list with a `static_assert` is published only once
> its entries are declared to stay (WP-980), and so is the same list with nothing in it that is local
> to a translation unit.

Facts behind it (run by the reviewers): with the list below and no policy the run ends exit 0, moved
0 of 5, no patch (an unrelated function after the list in the SAME opening does not move; a function
in `legacy::other` does). With a `static_assert` in the macro and no `--back-out`: exit 1,
`conflicts`, 2 `opening_not_written` items; with the proposed `stay` lines `base_verified`.

```
list.h:  ENTRY(alpha, 1)
         ENTRY(beta, 2)
m.cpp:   namespace legacy { namespace proj { namespace reg { int registered = 0;
         int add(int code) { registered += code; return code; } }
         namespace {
         #define ENTRY(NAME, CODE) namespace { using namespace reg; int NAME##_entry = add(CODE); }
         #include "list.h"
         #undef ENTRY
         }
         int unrelated() { return 1; }
         } }
         int main() { return legacy::proj::reg::registered == 3 && legacy::proj::unrelated() == 1 ? 0 : 1; }
```

### T2. `docs/wp/WP-986.md` near line 41, and the module comment of `wp506_recheck.rs`
The text says the second programs of the first three `wp506` tests are where a pin
`definition_recheck` is "STILL" what happens. At the old pin it did not happen. Replace the
paragraph by:

> The first three have a second program each: a template with an explicit specialization, where
> `acme` itself has another template of the name. These three also end otherwise at this pin. With
> `--site-ladders` and the digest off the base moves the template and its specialization (603, 669
> and 647 bytes); the head keeps both, with a pin `definition_recheck` (498, 531 and 520 bytes).

In "The digest off" write: "The programs known to end otherwise are the five above and the second
programs of the first three tests of `wp506_recheck`, with `--site-ladders`; the four first programs
of `wp506_recheck` and those three with `--back-out`; and the list of `directive-reader`." In the
module comment: "the check refuses", without "still".

### T3. `docs/wp/WP-990.md` lines 157 to 158, and `spec/landed/migrate/WP-990.md` section 2
False: that the rule accepts less for a reader verify refuses with more than 64 rows. Replace the WP
text ("(more than 64)", "the one case in which the rule accepts less") by:

> A judged control asks verify for every row of a reader, so its 64-row display limit does not cut
> them: a refused reader with 91 rows is accepted for its texts, at the base and now. `by_proof`
> still refuses a refused reader of which a row is missing.

In the spec's section 2 drop the sentence "Verify keeps a limited number of rows of a reader".

### T4. `spec/landed/migrate/WP-984.md` near line 47, the doc comment near `second.rs:403`, `docs/wp/WP-984.md`
The decisions of section 1 do not ask `digest_judges`. Replacement:

> `digest_judges` in `second.rs` is the one place that says whether the digest judges a run, by that
> premise. The look-up of the compilers (§2) and the report (§3) ask it; the decisions of §1 read the
> option and the same premise.

### T5. `spec/landed/migrate/WP-978.md` section 4 (near line 55), `docs/wp/WP-989.md` first line (line 9)
False: "The front end answers `unknown` for each (`SymbolNameString`)" and "symbol name in text:
refused under only". Replacement for the spec clause (say the same exception in the WP file):

> The front end answers `unknown` (`SymbolNameString`) for each, except for an asm label on an
> explicit specialization of a function template or of a member function of a class template, or on
> a friend declaration: there the digest is `equal`, `only` and `first` publish the image, and `off`
> refuses it.

### T6. `docs/wp/WP-989.md` lines 9 and 87, the comment near `wp989_literal_then_macro.rs:72`
"a macro that is defined there" is not the whole condition. Replacement:

> a macro defined there whose name does not start with `_` and is no standard literal suffix (s, sv,
> h, min, ms, us, ns, il, i; from C++20 d, y); g++ accepts it, Clang does not. A macro such as
> `__FILE__`, `__PRI64_PREFIX` or `h` is still read as a suffix, so the unit is refused.

### T9. `spec/landed/migrate/WP-993.md` section 1, last bullet
False for a written MEMBER guide (its entry has `is_unit` false, `unit` = the class). Replace by:

> A guide that the source writes is text, and its entry is as before: at namespace scope it is a
> unit with a members fact, and `spec/migrate.md` section 2.2 kind 4 ties it to its template.

### T10. `docs/wp/WP-987.md`, the record of its merge
The sentence of `spec/landed/migrate/WP-987.md` section 2 "The steps of the ladder and the other
spellings of kept names follow when no name has any." was deleted on purpose (it contradicts the two
rules above it). The merge record does not say so: add one line that does.

### T11. `docs/wp/WP-993.md`, "What is open": one more entry
`stay` of an alias template while its owned, constrained class template moves is refused: exit 1,
`conflicts`, one item: class `proof`, kind `DerivedChanged`, a gap, `legacy::proj::W::<operands>`,
`place/namespace` ("1 row(s) that differ have no known place"); nothing is published. With
`typename S` on both the class and the alias the run publishes. `src/m.cpp`, an empty `src/dep/`,
`clang++-19 -std=gnu++23 -Isrc -c src/m.cpp`, a policy file holding `stay legacy::proj::W`,
`--judged-control --closed-world --outcome-digest only --readonly src/dep`:

```
#include <concepts>
namespace acme::proj {
inline int other() { return 0; }
}
namespace legacy::proj {
template <typename S> concept Sink = requires(S s, int v) { s.put(v); };
template <Sink S> class Writer { public: explicit Writer(S& s) : sink_(s) {} void write(int v) { sink_.put(v); } private: S& sink_; };
template <Sink S> using W = Writer<S>;
}
struct Counter { int n = 0; void put(int v) { n += v; } };
int main() { Counter c; legacy::proj::W w(c); w.write(1); return c.n == 1 ? 0 : 1; }
```

Run it once and write what you get; if it differs from the text above, write what you saw.

### T12. `spec/landed/migrate/WP-996.md` section 2 (near line 43), the first line of `docs/wp/WP-996.md`, its PR text is left alone
ONLY IF `spec/landed/migrate/WP-996.md` is on `origin/main` when you reach the texts (fetch; then merge
`origin/main` into your branch as a merge commit). The sentences on a macro whose text names the moving
namespace ("the image does not parse ... nothing is published ... one `spelling` item of kind
`sema_undeclared_var_use`"; "is refused with a `spelling` item") hold only for the tested shape.
Replacement for the spec's section 2; the WP file gets the same limit:

> A macro whose text names the namespace that moves keeps that text, since no edit reaches it. Where no
> namespace `legacy` is left in the image, the image does not parse where the macro is expanded, nothing
> is published, and the list has an item of the class `spelling` with the place in the header and the
> place of the expansion (`a_macro_that_names_the_moving_namespace_is_a_spelling_item`). Where a
> `legacy` is left, the reader is judged as any other: a program whose macro names an entity that stays
> was published, and one where another entity of that name is left had a `proof` item.

### T13. `docs/wp/WP-996.md` near line 20 (the first limit), and the row of the spec's table for it
Same condition as T12. False: "A unit whose own name the text of a read-only macro spells ... still
stays, and the program is refused with one `spelling` item". Replacement:

> A unit whose own name the text of a read-only macro spells still stays in `legacy`, a template as a
> function. In an unnamed namespace, a program that calls it unqualified is refused with one `spelling`
> item (a test holds it), and one that does not use it ends with the digest unknown
> (`StayInUnnamedNamespace`). In a named namespace, the programs tried with non-dependent uses were
> published, those uses requalified to `::legacy::`; a dependent call in a template (`fixed(T(3))`) was
> refused with a `spelling` item (at `main` too).

In the spec's table row ("refused, one `spelling` item") add "in an unnamed namespace, and used".

### T7. One reader for commands that differ in the output alone
`spec/landed/migrate/WP-992.md`: keep the sentence that two commands of one file that differ only in
`-o`, `--output=`, `-MF`, `-MT`, `-MQ`, `-MJ` are ONE reader and so one item (this was accepted).

### T8. WP-984's record of its round 3 merge names the wrong file
`docs/wp/WP-984.md` near line 47: the table of conflicted files lists `sweep/control.rs` and omits
`sweep/control/conflicts/overrule.rs`. By `git show --remerge-diff 4a31ff24986d`, `overrule.rs`
conflicted (`in_core` / `list_overruled`) and `control.rs` did not. Add the `overrule.rs` row and
name `control.rs` as adapted without a conflict.

## The list

### D1. The plan item proposes a `stay` line that does not help and can break a reader
The item of a plan gap (class `plan`, `unit_unknown`) proposes `stay <unit>` (also written to
`rounds/steps.proposed`). Given back with `--steps`, the gap stays, and a reader that the image
passed no longer parses (`use of undeclared identifier 'ext_count_'`): the list gains a second
item. Program: `UNPLACED` of `tests/migrate_run/plan_gaps.rs` as `m.cpp` (c++17 or c++23), a second
trivial file, the test's ENGINE options and `--rounds-dir`; then the same run with `--steps
<rounds>/steps.proposed`: 1 accepted, 1 not parsed, items `sema_undeclared_var_use` +
`unit_unknown`. Change (list text only, `sweep/control/conflicts/resolutions.rs` near 298): a plan
item proposes NO step; its ready line says that no step lifts a plan gap and that the gap is to be
reported with the unit's name. The test that applies the line is restated: no line is proposed,
`steps.proposed` holds none for the item. Spec section 3 and the WP file say the same.

## The gate

### G1. A test binary cut at the lane's limit prints nothing
The `xtask` test binary of the `test` lane hung on three heads (cause unknown) and the log showed
nothing of it. Change the gate (`xtask`, NOT `.github/workflows/`): when a test binary is stopped at
its time limit, print the output it wrote so far (at least its last 200 lines) and the names of the
tests that had started and not ended. One test of that with a binary that sleeps.
