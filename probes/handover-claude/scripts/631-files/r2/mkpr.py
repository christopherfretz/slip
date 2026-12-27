s=open('$BUILD/631r/pr447.md').read()
def r(a,b):
    global s
    assert s.count(a)==1,a; s=s.replace(a,b)
r('''A finding says that there is no proof. It does not say that the values change, and in the probe programs about as many refused programs keep their values as change them (table below). In real code the finding was rare: none in the LLVM and clang units below.
''','''A finding says that there is no proof. It does not say that the values change. In programs built around start-up order the gate does not tell the two apart: at C++20 it refuses 204 that change their values and 200 that keep them (table below). This is an interim guard. WP-674 is to compare the start-up lists themselves, and to refuse only a unit whose list differs.

How often real code meets the finding is shown by the slice below, not by these programs.
''')
r('''That 193 of the 213 programs that keep their values are refused here is a property of these programs: they were built around start-up order. In the LLVM and clang units below the gate's rule refuses none.
''','''That 193 of the 213 programs that keep their values are refused here is a property of these programs: they were built around start-up order.
''')
r('''LLVM and clang, the gate's rule on both images of a prepared rename of `llvm` to `mason`:
''','''### LLVM and clang

First the **rule** alone, not this gate. `slip_digest::start_up` was asked about both images of a prepared rename of `llvm` to `mason`, all files of the new image at hand:
''')
r('''The gate's own cost in `migrate run` on the slice is not measured: the slice was not run at this head. The figure follows in a comment.
''','''Then the **gate**, in `slip migrate run` on the slice. An earlier version of this text said only that the slice was not run at the head. It left out that an earlier run, at a commit whose gate is byte for byte the same, had published nothing: 0 of 3,090 references moved. Of the 146 units that the gate parsed, 29 were `undecided`, and one is enough to withhold the image. The other 117 had no finding. The table above did not show this, because it does not go through the gate.

- Cause: the gate gave its second parse the new text of the main file only. It added a moved header when a parse that had reached the end of the unit had read it from the disk. The front end stops a parse at the 20th error and then gives no list of files. A main file with 20 or more uses of the new namespace, whose header still opens the old one, never came that far. All 29 units stopped with 20 errors and no list of files.
- Repair: the second parse starts with every moved file that the unit's round-0 parse read. Verify has always loaded the image this way.
- Tests: `a_unit_whose_owned_header_moves_with_it_is_decided` has a program that keeps its values (published, no finding) and one of the same files that does not (refused, `order_sensitive`), with the namespace opened in a header, in a header behind a header, and in a header that a computed include names. Without the repair they are `undecided`.

With the repair, on the slice:

@SLICES@
''')
r('''The first three have tests that pin today's answer. Those of the second and third say when they are to turn round.
''','''The first three have tests that pin today's answer. Those of the second and third say when they are to turn round.
''')
a=s.index('WP-668 owns this and two relatives'); b=s.index('\n',a)
s=s[:a]+'''WP-668 owns this and the two below.
- The order of variables that a template puts in a named linker section, when the program reads the section as an array. They are constant, so nothing starts. Test `the_order_of_a_named_section_is_missed`: g++ 14.2 7 -> 50 at -O0 and 50 -> 7 at -O2; clang 19.1 7 -> 7; with g++ 13.3 the program does not link, before or after the move.
- An `asm` statement in a function template that writes to `.init_array`. Test `an_asm_that_writes_a_start_up_entry_is_missed`: g++ 13.3 and g++ 14.2 7 -> 50 at -O0 and -O2, clang 19.1 7 -> 7. Both tests run at C++17, C++20 and C++23, with and without `--site-ladders`.'''+s[b:]
r('''The first three have tests that pin''','''All but the last have tests that pin''')
r('''Those of the second and third say when they are to turn round.''','''Those of the second to the fifth say when they are to turn round.''')
r('''says nothing about the start-up order of instantiated variables, and `spec/landed/verify/WP-631.md` now says so.''','''says nothing about the start-up order of instantiated variables, and `spec/landed/verify/WP-631.md` now says so. `slip verify` also prints it, in one line, when it compared at least one unit: "note: the start-up order of instantiated variables was not compared; `slip migrate run` compares it". No exit status, verdict, digest or report changes. The callers that read verify's output look for lines that begin with `plan` or `run`, or read the JSON report.''')
r('''## Known wrong
''','''A call that resolves is enough for a wrong start-up order. In `touch(legacy::E{})` the move adds a candidate that is looked at and rejected, and rejecting it instantiates a class template earlier. No lookup fails, and verify accepts the image. Twelve ways to write such a call (ten at C++17) are in the test `an_order_changed_by_a_rejected_candidate_is_not_published`, at C++17, C++20 and C++23, and none is published. Without `--site-ladders` the gate refuses each with `order_sensitive`. With it, three of them (a concept, a requires-expression, a failed candidate) are withheld before the gate, as `reader_not_accepted`, and the gate refuses the rest. Eleven of the twelve give 7 before the move and 50 after it with clang 19.1, g++ 13.3 and g++ 14.2, at -O0 and -O2. The twelfth, a plain function template, gives 7 both times and is refused all the same.

### An image that verify did not read

The last step of a run built and published the image of an accepted edit set itself when neither the gate nor the judge had left one. Verify had not read that image. By reading, one combination can reach this: `--judge-rounds` with `--residue-budget`, without `--site-ladders`, when the judge refuses its image, the refused reader is already frozen, nothing is left to pin, and the refusals left fit the budget. No program is known that does. Such a set is now withheld as `verify_rejected`; with `--site-ladders` it already was, as `reader_not_accepted`. The function that built the image had no other caller and is removed. The test `wp631_an_image_that_verify_did_not_read_is_withheld` drops the image at the end of a whole run by a test hook, without a judge, with one, and with site ladders; it is not a program that gets there by itself. With a panic in that branch all 792 tests of `migrate_run` still pass, so none of them gets there either.

## Known wrong
''')
r('''wp631_start_up.rs` (15)''','''wp631_start_up.rs` (20)''')
r('''the acceptances, the cache and the known wrong cases.''','''the acceptances, the cache, the known wrong cases, and the line of `slip verify`.''')
r('''It stays as a safeguard without a test.
''','''It stays as a safeguard without a test.
Nine more for the repair and the line of `slip verify`. Eight are killed: the second parse given the main file only, the list of files lost for a fresh and for a kept answer, and five of the condition and the output of the line. One survives: the second parse given no moved file at all. It changes no answer. That parse sees the old image, reaches its end and names every moved file, so the next one has them all; it costs one parse more.
The old step that published an image verify did not read, put back: the new test fails. Such an image is published again without a judge and with one. With `--site-ladders` that step cannot be reached, because `reader_not_accepted` withholds the set before it, so there the old code gives the same answer.
''')
r('''The head is the merge with main 3d68afcb99 and one commit of tests and texts after it.''','''The head is the merge with main 3d68afcb99, one commit of tests and texts, the repair of the gate, two commits of tests, texts and the line of `slip verify`, one that withholds an image that verify did not read, and one line in a test for Clippy.''')
r('''Lint, the format check and Clippy pass at the head. The full suites at the head `84d0b50709` ran in the hosted check: run 51343901931, all nine jobs green.''','''Lint, the format check and Clippy pass at the head. The test programs that the last commits touch pass on this machine: before the last two commits `verify` (331, 22 ignored), `verify_overlay` (5) and `verify_wrong_images` (417, 3 ignored); after the commit that withholds the unread image `cli` (23), `enumerate` (33), `migrate_run` (792), `migrate_survey` (56), `ownership_fold` (12), `pitfalls` (24), `rename` (86), `stages` (44) and `wp530_driver` (11); at the head the unit tests of `slip_cli` (484) and the 20 of `wp631_start_up.rs`. None failed. The full suites ran in the hosted check at `84d0b50709`, before the repair: run 51343901931, all nine jobs green. @HOSTED@''')
open('$NOTES/631-files/pr-447-r2.md','w').write(s)
