# KR25 — which bytes of a file a unit compiled

A request from Slip to Kiln. Status: not sent. Read against Kiln
`406a83cea` (the revision Slip's WP-545 branch pins); `crates/kiln_pp` and
`spec/pp.md` are the same at Kiln main `ec5500e90`. No query of this kind
exists at either revision.

This file is self-contained: it needs nothing from Slip's repository.

## The Slip need

Slip's verify step parses each translation unit twice, before an edit (the
pre image) and after it (the post image), and compares what the two parses
resolved. A user may allow named units that do not parse. Slip must then
prove, for every edit, that at least one unit that does parse really compiled
the edited text. Otherwise the only unit that reads the edit is one with no
verdict, and the run would be accepted without saying so.

"Really compiled" has been approximated three times and was wrong three
times. The last approximation was "the file is in the unit's input list".
That list also holds files the unit only probed:

```cpp
// a.cpp: parses. Its input list holds only.h.
#if __has_include("only.h")
#endif
int f(int x) { return x + 1; }

// bad.cpp: does not parse; allowed by the user. The only unit that enters only.h.
#include "only.h"
missing_type broken;

// only.h: an edit here was accepted on a.cpp's verdict.
/*gap*/
```

Entering the file is not enough either. The same wrong acceptance follows
when a.cpp enters only.h and the edit is in text a.cpp did not compile:

```cpp
// only.h
#ifdef GAP_SIDE            // defined by bad.cpp only
int skipped_here;          // (1) a.cpp skips the group
#endif
#define CALL(x) helper(x)  // (2) a.cpp defines CALL and never expands it
#define QUIET(e)
inline void h(int v) { QUIET(v + 1); }   // (3) a.cpp drops the argument
#if 1
#elif GAP_SIDE2            // (4) a.cpp never evaluates the condition
#endif
```

In all four places a.cpp's two parses are equal whatever the edit writes,
C++ or not.

Every fact needed is in the preprocessing record already: `conds()` and
`group()` for (1) and (4), `incs()`, `instances_of()` and `queries()` for
the probe, `fates()` for (3), the expansion table for (2). Composing them
outside Kiln needs token boundaries, the tiling of directive lines and
groups, and the rules the `fates()` documentation lists as "no fates" (an
operator or parameter of a replacement list, text in a skipped group). That
would be a second reader of the source in Slip, which Slip does not build.
So the request is for one query that Kiln answers and tests.

## What is asked

### 1. The query

```rust
impl PpRecord {
    /// Whether this unit compiled every byte of `range` of `file`'s text
    /// (offsets in `SourceManager::text(file)`).
    pub fn compiled(&self, sm: &SourceManager, file: FileId, range: Range<u32>) -> Compiled;
}

pub enum Compiled {
    /// Every byte of the range is compiled.
    Yes,
    /// The byte at `at` is the first that is not, and why.
    No { at: u32, why: NotCompiled },
    /// The record cannot say for the byte at `at`.
    Unknown { at: u32 },
}

pub enum NotCompiled { NotEntered, Skipped, NotEvaluated, NotExpanded, Dropped, Ignored }
```

The names are a proposal. What matters is the contract below, and that
`Yes` is never given where the contract says otherwise. Slip treats `No`
and `Unknown` alike (not compiled); the reason is for the report.

### 2. The contract

A byte of a file is **compiled** when it is compiled in at least one
**entered instance** of the file: the main file, a `-include` file, or an
inclusion with outcome `Entered`. A file with no entered instance has no
compiled byte (`NotEntered`): a file only probed by `__has_include`,
`__has_include_next` or `__has_embed`, a file read by `#embed`, a header
unit that was imported, a file whose every inclusion was skipped by
`#pragma once` or a guard.

Within one entered instance:

- **A byte in a skipped group** is not compiled (`Skipped`). This includes
  the directive lines inside it, which are read only for nesting, and the
  whole body of a file whose guard macro was already defined.
- **A byte of no preprocessing token** (white space, a comment, a line
  splice) outside a skipped group is compiled. One exception: in the
  replacement list of a `#define`, it is compiled only if the definition
  was expanded at least once (`NotExpanded` otherwise).
- **A token in running text** (not on a directive line) is compiled when
  at least one of its fates, followed to its end, is one of these:
  `Delivered`; `Directive`, the directive having been executed; `Invoked`.
  `Stringized` and `Pasted` are followed into the made token; copies are
  followed as `fates_of_copy` does. A token whose fates are all `Dropped`
  is not compiled (`Dropped`). A token with an `Unrecorded` fate and no
  counting fate is `Unknown`.
- **A token on a directive line** outside a skipped group:
  - `#if`, `#ifdef`, `#ifndef`, `#elif`, `#elifdef`, `#elifndef`: the `#`
    and the directive name are compiled. The operand is compiled when the
    condition was evaluated, and not when the outcome is `NotEvaluated`
    (`NotEvaluated`).
  - `#else`, `#endif`: compiled.
  - `#define`: the `#`, the name `define`, the macro name and the parameter
    list are compiled. A replacement-list token is compiled when some
    expansion of this definition used it: a plain token by a counting fate
    of its copy, a parameter by being substituted, an operator (`#`, `##`,
    `__VA_OPT__`) by being applied. A token no expansion used, such as one
    inside a `__VA_OPT__` that was never taken, is not compiled. A
    definition never expanded has no compiled replacement-list token
    (`NotExpanded`), even if `#ifdef` or `defined` tested its name.
  - `#undef`, `#include`, `#include_next`, `#import`, `#embed`, `#line`,
    `#error`, `#warning`, the null directive: compiled. (For `#embed` this
    is the directive line, not the embedded file.)
  - `#pragma` and `_Pragma`: compiled when the preprocessor executed the
    pragma, or passed it on and the parser acted on it. A pragma the front
    end ignores is not compiled (`Ignored`). If Kiln cannot tell which
    pragmas the parser ignores, the operand of every pragma the
    preprocessor does not execute itself answers `Ignored`.
- **Anything the record does not hold** is `Unknown`: a record that is not
  `PpRecordScope::Full`, a gap of the record that touches the file, text
  after the point where preprocessing stopped early, a buffer whose load
  report is not clean (the offsets would not be the file's).

A range is `Yes` when every byte in it is compiled. Different bytes may be
compiled in different instances of the file. An empty range is `Yes`.

The boundary the contract draws: a compiled token reached the parser, or
the preprocessor used it up in a directive it executed or an invocation
that happened. Text the unit only stored (a replacement list), skipped,
dropped or never opened is not compiled, however the unit's own parse
ended. What the parser then did with a token it received is not part of
this query.

Two points where Slip asks Kiln to say what holds:

- If Kiln has, or later gains, a mode in which the parser receives tokens
  and discards them unparsed (skipped function bodies, delayed template
  parsing), those tokens are not compiled. Slip found no such mode at
  `406a83cea` by search, not by proof.
- If a file can end early for the preprocessor while the unit's status
  stays OK, the bytes after that point are not compiled.

### 3. One question: the `-E` client

`Fate::Delivered` is documented as "the client (the parser, or `-E`)
received it". Slip will ask the query on a second run of the unit over the
pre image, and that run needs no parse. Is `compiled` the same for a run
that stops after preprocessing as for the full front end, on the same
input? Where it is not (pragmas the parser handles, header-unit imports),
the `-E` answer must be `No` or `Unknown`, never `Yes`. If Kiln can promise
this, Slip uses the cheaper run; if not, Slip runs the full front end twice.

### 4. Tests asked of Kiln

- **Tiling.** For every entered file of a corpus unit, every byte has one
  answer, and the `No` ranges of an instance are exactly: its skipped
  groups, its not-evaluated operands, its unexpanded replacement lists, its
  dropped tokens, its ignored pragmas.
- **Closed world, the direction Slip's soundness needs.** For every file
  token the query calls compiled by a fate, the client received a token
  spelled or made from it, or a directive or invocation that the record
  lists consumed it. Checked against the received locations as
  `check_fates` is, so that a `Yes` cannot come from the query's own walk
  alone.
- **Differential.** Take a maximal `No` range and replace its bytes with
  other bytes that keep the line structure (the same line ends, no `#` at
  the start of a line, quotes and parentheses balanced). The client's token
  stream and the outcome of every directive are unchanged. This is the
  property Slip relies on in reverse: text for which it holds is text the
  unit cannot vouch for.
- **The reproductions below**, as named tests.

## Reproductions

Each is one unit. Expected answers are for the bytes marked.

```cpp
// R1: probe only. compiled(only.h, any range) == No { why: NotEntered }
#if __has_include("only.h")
#endif
```

```cpp
// R2: __has_include_next from inc1/only.h probes inc2/only.h (-Iinc1 -Iinc2).
// inc1/only.h:
#if __has_include_next(<only.h>)
#endif
// main:
#include <only.h>
// compiled(inc2/only.h, ..) == No { NotEntered }; inc1/only.h line 1 == Yes
```

```cpp
// R3: #embed only. compiled(data.h, ..) == No { NotEntered }
const char d[] = {
#embed "data.h"
};
```

```cpp
// R4: guard defined outside. only.h is entered; its body is one skipped group.
// only.h:
#ifndef ONLY_H
#define ONLY_H
int body;            // No { Skipped }
#endif
// main:
#define ONLY_H
#include "only.h"
```

```cpp
// R5: second inclusion skipped, first entered. only.h:
#pragma once
int body;            // Yes (compiled in the first instance)
// main:
#include "only.h"
#include "only.h"
```

```cpp
// R6: groups and conditions.
#if 0
int a;               // No { Skipped }
#endif
#if 1
int b;               // Yes
#elif UNSEEN         // `UNSEEN`: No { NotEvaluated }; `#elif`: Yes
int c;               // No { Skipped }
#else
int d;               // No { Skipped }
#endif
```

```cpp
// R7: replacement lists.
#define NEVER(x) helper(x)      // `NEVER`, `(x)`: Yes; `helper(x)`: No { NotExpanded }
#define USED(x) (x)             // all Yes
#define TESTED 1                // `TESTED`: Yes; `1`: No { NotExpanded }
#ifdef TESTED
#endif
#define OPT(x, ...) x __VA_OPT__(+ __VA_ARGS__)   // `+ __VA_ARGS__`: No (never taken)
int v = USED(1) + OPT(2);
```

```cpp
// R8: arguments.
#define QUIET(e)
#define LOUD(e) (e)
#define STR(e) #e
#define DROP_STR(e) QUIET(STR(e))
void h(int v) {
  QUIET(v + 1);      // `QUIET ( )`: Yes (Invoked); `v + 1`: No { Dropped }
  LOUD(v + 2);       // Yes
  (void)STR(v + 3);  // Yes (stringized into a delivered token)
  DROP_STR(v + 4);   // `v + 4`: No { Dropped } (its copy lands in an argument that is dropped)
}
```

```cpp
// R9: the same file entered twice with different macros. part.def:
#ifdef WANT_A
int a;               // Yes (first instance)
#endif
#ifdef WANT_B
int b;               // Yes (second instance)
#endif
#ifdef WANT_C
int c;               // No { Skipped } in both
#endif
// main:
#define WANT_A
#include "part.def"
#undef WANT_A
#define WANT_B
#include "part.def"
```

```cpp
// R10: pragmas.
#pragma once                    // Yes
#pragma some_unknown_tool name  // `some_unknown_tool name`: No { Ignored }
```

```cpp
// R11: text the parser received and did not instantiate: Yes.
template <class T> int t(T v) { return v.member; }
```

## Cost

The query is asked for a few ranges per unit (the spans of one edit set),
only in runs that allow an unparsed unit. It needs the fates index, which
is built on the first query. No stored column is asked for. A whole-file
form (`uncompiled(file) -> Vec<Range<u32>>`) would serve Slip equally if it
is the cheaper thing to build.

## What Slip does with it, and what it does not build

Slip asks `compiled` once per edit span and side, stores the yes answers in
the verify shard, and decides allowances from those. Slip builds no lexer,
no walk over `conds()`, `incs()` or `fates()` for this, and no fallback:
until the query exists, the unit that needs it does not land.
