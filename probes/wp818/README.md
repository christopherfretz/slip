# WP-818: what rejected the images of the four units

From the stored runs of `docs/wp/WP-818.md`, "Figures"; nothing was run again.
Paths are relative to the source root. `<out>`, `<standin>` and `<source>` are folders of
the runs.

- `judgments.tsv`: all 12 judgments of the `best,wide,print` run: each reader's
  status, number of errors and first error.
- `rejected/plan<N>-<reader>.tsv`: all rows that were not waived in the last
  judgment of plan N, the one that the stay was made from. A reader that does
  not parse has all its errors there, not only three. Plans 1, 2 and 7 had
  earlier judgments (1, 2, 4 and 10); the run keeps only their status and first
  error. Rows with the reason `unverified` are undecided: that reader parses
  and is held, and has no definite finding unless the kind is `Added` or
  `Removed`.
- `holds-lookup_apart.tsv`: the 31 holds after plan 1, by place of the lookup,
  with the errors of that reader at that place.
- `holds-named.tsv`: the 3 `refused_name` holds and the `diagnostic` one. The
  errors are matched by the name in the message.
- `plan1-not-movers.tsv`: the 80 entities that plan 1 does not move, by reason.
- `print-lines.txt`, `log-*.txt`, `summary-*.json`: the lines of `print`, the
  logs and the summaries of both runs. The run with the switch unset has no lines
  of `print`. Long lists are left out of the summaries and say so.

## SourceManagerTest.cpp, plan 6

The rows `Removed` and `Added` are one directive: `using namespace clang;`, line
27, in the source and in the image. The text is the same in both. No edit
touches it in any of the 12 images, and no second directive is added. In the
image a part of what was in `clang` is in `llvm`, so the same text names less.

**The image was wrong for another reason.** The run's own compiler check of this
reader says (`log-*.txt`, "not confirmed"):

    TargetInfo.h:255:23: error: unknown type name 'FloatModeKind'; did you mean 'llvm::FloatModeKind'?

Line 255 is `LLVM_PREFERRED_TYPE(FloatModeKind)`, in a class that stays in
`clang`, while the enum moves. The next line has the same name in a bit-field
width and is requalified. The macro is `__attribute__((preferred_type(T)))`.
Kiln lists that attribute as one that it accepts and ignores
(`kiln_sema/src/attr_triage.rs`, class C). So it seems to look nothing up in the
argument: it reports no error (`judgments.tsv`, judgment 9), and Slip gets no
name to edit. To waive only the directive's rows would accept an image that does
not compile, unless the compiler check stops it.

A small program for it, **not run**:

    namespace legacy { enum class K { a }; }
    namespace legacy { struct S { __attribute__((preferred_type(K))) unsigned k : 1; virtual void f(); }; }

with `K` moving and `S` staying. Clang needs the name qualified; Kiln is expected
to accept it as it is.
