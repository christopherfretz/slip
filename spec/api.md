# The transform API: `<slip/meta.h>`, version 0

A transform is a C++ program. Slip compiles it once and evaluates it at
compile time, inside Kiln's constant evaluator, once for every translation
unit being refactored. The program asks questions about that translation
unit and asks for edits. This specification defines what the program may
say and what Slip must answer.

Rationale is in `docs/design/01-transform-api.md`; where that document and
this one differ, this one is the contract (§13). What the API rests on in
Kiln is recorded in `docs/design/notes/kiln-landed-2026-11.md`.

Three texts are normative together:

| Text | What it fixes |
|---|---|
| This file | Meaning: what every name does, what every failure is |
| `resource/include/slip/meta.h` | The declarations of layer L1, exactly as shipped |
| `resource/include/slip/__intrinsics.h` | Layer L0: operation numbers and the result word |

Two transforms are part of the conformance suite and are referenced from
§10: `resource/examples/swap_arguments.cpp` and
`resource/examples/rename_function.cpp`.

## 1. Terms

- **Subject**: the code being refactored. A **subject unit** is one
  observer of `spec/model.md` §7: one translation unit under one command
  line, parsed by its own Kiln instance.
- **Transform unit**: the translation unit that holds the transform, with
  everything it includes. It is parsed by a different Kiln instance.
  Nothing of the subject is visible to it as C++: not a type, not a macro,
  not a header.
- **Host**: the part of Slip that answers the transform (`slip_script`).
- **Run**: one evaluation of an entry point (§2.3) against one subject unit.
- **Layers**: L0 is the private intrinsic layer (§3). L1 is
  `namespace slip`, the contract (§4 to §8). Libraries written against L1
  are L2 and are not specified here.
- **Unit order**: the order of the token sequence of the subject unit after
  translation phase 4. Every declaration, written name and expression has a
  first token in that sequence, and two of them are ordered by it. Two
  things with the same first token are ordered outermost first.

## 2. The transform universe

### 2.1 The transform unit

1. A transform is one source file. Slip compiles it as Kiln would compile

   ```
   kiln -std=c++26 -fsyntax-only -fkiln-reproducible-time -ftemplate-depth=512
        -I <resource>/include  <author's options>  <transform file>
   ```

   where `<resource>` is the resource directory of the running Slip. The
   template depth is half Kiln's default so that every recursion a run
   can drive reaches a limit of Kiln's before the host's stack (§2.5
   rule 5).
2. The author's options are `-I`, `-isystem`, `-D`, `-U` and `-include`,
   in the order given. Any other option is the error `transform-option`.
   `-D` is how a transform is given parameters. A value that begins with
   `@` (Kiln would read a response file, which can bring in any option) or
   holds a NUL byte is also `transform-option`, as is a transform file or
   resource directory whose path does. The values of `-I`, `-isystem` and
   `-include`, the transform file and the resource directory must be
   absolute paths, or it is `transform-option`: the transform's command
   and identity (§2.2) must not depend on the worker's working directory.
3. The target is the one Kiln chooses by default on the machine that runs
   Slip, and the C++ standard library is the one Kiln finds for it. Both
   are inputs of the transform's identity (§2.2). Version 0 requires of
   the library only that `<string>`, `<string_view>` and `<vector>` are
   usable in constant evaluation.
4. `__DATE__`, `__TIME__` and `__TIMESTAMP__` are those of the Unix
   epoch (`Jan  1 1970`, `00:00:00`, `Thu Jan  1 00:00:00 1970`).
5. A transform unit with an error is the error `transform-compile`. Its
   diagnostics are shown to the author as Kiln renders them. No subject
   unit is parsed for a transform that does not compile.
6. A transform unit may not use `#embed` or `__has_embed`, in its file or
   in any file it includes: the resources they read are not part of its
   identity (§2.2). It is the error `transform-compile` ("`#embed` is not
   supported in a transform"), naming the file and the line. A `-D`
   option whose replacement holds the letters `embed` is refused with the
   options (rule 2): a macro of the command line is in no file. The check
   is conservative: it may refuse such a word in a comment or a literal,
   and it cannot see `__has_embed` built by `##` from parts none of which
   is `embed` (accepted until Kiln reports the resources a unit consulted,
   `docs/requests/KS2-amendment-2.md` K3).
7. `<slip/meta.h>` parses under any C++26 implementation. Outside a Slip
   transform unit the functions of §6 and §7 are declared and cannot be
   evaluated. This is so that an editor or another compiler can check a
   transform; it promises nothing else.

### 2.2 Identity

```
TransformId = H("slip.transform.v0",
                api level (§8.2, the value of __slip_lib_meta),
                the host: the versions of Slip and of its Kiln,
                the command line of §2.1 with <resource> and every path as given,
                the target (§2.1 rule 3): its triple, the digest of the predefines,
                for each file the unit read, in the order first read:
                    its path as given (spelled on disk when it is a real
                    path, edits.md §2.1), the digest of its content)
```

`H` is the hash of `spec/model.md` §3, over the record (`spec/model.md`
§2)

```
api_level:     uv
host:          str             `slip --version`'s line: "slip <version> (kiln <version>)"
command_line:  list<str>       the words given to Kiln after the program name
triple:        str             the target's normalised triple, as Kiln writes it
predefines:    digest          content digest of the unit's predefines buffer
files:         list<File>      File := path: bytes, content: digest
```

The predefines buffer is what Kiln reads before the transform file and
from no file: the target's predefined macros, then a `#define` or
`#undef` line for each `-D` or `-U`. Its digest covers what the target
makes visible to the preprocessor, and the triple what it makes visible
to constant evaluation (sizes, alignments, endianness). The C++ standard
library of rule 3 is in `files`. `host` stands for the host's own
behaviour (how it runs and classifies, its operations), which the
headers' digests do not cover: a cache keyed by the id (`spec/exec.md`)
does not outlive a release of Slip or Kiln. It does not tell two
development builds of one version apart; a cache that must is keyed on
the build as well (`spec/landed/api/WP-089.md`). A change of this record
is a new tag. A run of Slip has one `TransformId`.
It is held by the run's transform request (`spec/edits.md` §3), whose
content id is the **request id**. Every result of the map phase carries
the request id, and reduce refuses to combine results that carry
different ones: the refusal is by request id, so results of one
transform under two requests (other ownership, other options of the
command) are not combined either. A worker whose own compilation of the
transform unit gives another `TransformId` than the request holds fails
its jobs.

The host accepts a transform unit only if the two headers it read under
`<resource>/include/slip/` are byte for byte the ones this Slip was built
with (error `transform-header`). Operation numbers are therefore private
to one build.

### 2.3 Entry points

1. An entry point is a function in the global namespace with a reserved
   name. Version 0 defines one:

   ```cpp
   consteval void transform();
   ```

2. The name must designate exactly one function (redeclarations of it are
   allowed), which is `consteval`, takes no parameter, returns `void` and
   is defined. Each violation is its own
   error, checked before any subject unit is parsed:

   | Error | Condition |
   |---|---|
   | `entry-missing` | no declaration named `transform` in the global namespace |
   | `entry-overloaded` | the name designates more than one function |
   | `entry-not-function` | the name is something else |
   | `entry-not-consteval` | not an immediate function |
   | `entry-parameters` | it has a parameter |
   | `entry-type` | it returns anything but `void` |
   | `entry-undefined` | declared and not defined |

3. The names `reduce`, `prepare` and `repair` are reserved for entry points
   of later versions. A version 0 host refuses a transform unit that
   declares a function of one of those names in the global namespace
   (error `entry-reserved`).
4. "In the global namespace" means a member of it as §6.1 rules 3 and 5
   define members: a declaration in an inline or unnamed namespace of it
   is one; a name that a using-directive or a using-declaration brings in
   is not. With `#include <numeric>` and `using namespace std;` the unit
   does not declare `reduce`; a `transform` reachable only through
   `using namespace n;` or `using n::transform;` is `entry-missing`. A
   deleted `transform` is `entry-undefined`.

Rejected: marking entries with an annotation (it needs reflection over the
transform unit and buys nothing while there is one entry); a registration
macro (macros are the hardest part of the subject and should not be the
first thing an author meets); an entry with parameters (Kiln's sessions do
not pass arguments, and in version 0 the only possible argument, the
subject unit, is ambient).

### 2.4 Runs

1. **One run per subject unit.** For each subject unit the host evaluates
   `transform()` exactly once. The transform finds its own sites with the
   queries of §6 and loops over them.
2. A run sees exactly one subject unit. It cannot learn that others exist.
3. **Isolation.** A run starts from the state of the compiled transform
   unit. No object, no value and no host-side object (a `code`, a `group`,
   a recorded effect) of another run is reachable from it. Whether a
   template of the transform unit was instantiated by an earlier run is
   not observable, including through step counts and diagnostics.
4. A subject unit that Kiln could not parse without errors is not given to
   the transform; `spec/exec.md` says what happens to it.
5. The transform unit is compiled once in each worker process and kept
   for every job the process serves. Its compiled form is never shared
   between processes or written to disk in version 0.

Why per unit and not per site. An empty run costs about 75 ns, so the cost
of a run does not decide this. What decides it:

| | One run per unit (chosen) | One run per site |
|---|---|---|
| Finding sites | a query the transform writes | a selector language the host must define first |
| Work common to all sites of a unit (lookups, tables) | done once | repeated, or cached by the host between runs, which breaks isolation |
| What a failure discards | the unit's results, which is the unit `spec/exec.md` already retries and reports | one site, leaving a unit half transformed |
| Budget | one deterministic bound per unit | a bound per site and still one per unit |
| Needs from Kiln | nothing more | entries with arguments (not built), or a host call to fetch "the current site" |

Per-site evaluation remains possible later as a host-side loop that runs
an action entry once per match (§9); nothing here prevents it.

### 2.5 Budgets and cancellation

1. A run has three budgets, the same for every run of one Slip run:

   | Budget | Default | Counts |
   |---|---|---|
   | steps | 2^32 | evaluator steps, including the steps a host call is charged (Kiln `spec/host-calls.md` §2); in a debug build, minutes of evaluation (a plain loop runs about 7 million steps a second, so 2^32 take about 10 minutes; the review of WP-089 measured about 100 s on heavier steps) |
   | bytes | 256 MiB | storage the evaluation allocates |
   | depth | 4096 | nested calls |

2. Budgets are deterministic: whether a run exhausts one depends only on
   the subject unit and the `TransformId`, never on the machine, on load,
   or on earlier runs. There is no wall-clock limit inside a run; the
   observer's time limit is `spec/exec.md`'s.
3. Host-side objects are bounded separately (§7.7), because the evaluator
   does not see the host's memory.
4. Cancellation is only for shutting a worker down. A cancelled run has no
   result at all.
5. **The thread and the stack of a run.** A compiled transform is run
   only on the thread that compiled it. Before Kiln WP-2410 a run on
   another thread was checked against the compiling thread's stack guard:
   a run that instantiates (reflection's `substitute` and what reads its
   result, at any depth) failed there with "stack exhausted" by the
   history of the threads, and the flag was sticky, so every later run of
   the unit failed too. Kiln WP-2410 (in the pin since WP-066) checks the
   running thread's guard and restores Kiln's flag when the run leaves
   (`crates/slip_kiln/tests/session.rs` `kn1_…`), lifting that cross-thread
   hazard (`spec/landed/exec/WP-148.md`). Slip keeps the compiling-thread
   check in `slip_script::driver::Loaded::run` for now because it
   guarantees that the running thread is the one whose stack (`STACK`,
   256 MiB) and Kiln `StackGuard` were checked at load time (another
   thread, such as a subject front-end thread with a smaller
   `-fkiln-stack-size=`, need not have 256 MiB or a matching guard), and
   a session runs one evaluation at a time (`&mut self`). A run on
   another thread is still refused before it reaches Kiln, as an error of
   the worker that ends nothing (lifting the check is proposed in
   `docs/wp/WP-148.md` and deferred to supervisor decision). The compiling
   thread has a stack of 256 MiB:
   with the template depth of §2.1 rule 1, each recursion a run can drive
   (constexpr calls, which the evaluator keeps off the native stack and
   the depth budget bounds; class, variable, function and alias template
   instantiation, substitution into constraints, deduction, lambdas) then
   reaches Kiln's own limit (`not-constant`) or a budget before the
   stack, in a debug build, with a margin of at least four. Kiln's stack
   guard tripping during a run is then a defect of the host, never the
   transform's: the run is `host-failure` and the compiled unit is not
   run again. Expression nesting within one declaration is bounded by no
   limit of Kiln's; a transform that nests so deep that it trips the
   guard gets `host-failure` too. A trip while the transform unit is
   compiled is the host's limit, `host-failure` (§12), not
   `transform-compile`.

### 2.6 Where the host may be reached

A function of §6 or §7 (every function of L1 declared `consteval`) is a
**host function**. The subject is run-time data of the transform program:

1. A host function may be evaluated only as part of a run: by the entry
   point and by what it calls.
2. It must not be evaluated while the transform unit is compiled: not in
   the initialiser of a variable at namespace scope, a `static_assert` at
   namespace or class scope, or a `consteval` block. The transform unit then fails to compile
   (`transform-compile`).
3. Inside a run it must not be evaluated by a constant expression that the
   run's code contains or instantiates: a template argument, an array
   bound, the initialiser of a `constexpr` variable, the condition of
   `if constexpr`, a `case` label, a `static_assert`, a constraint, a
   `noexcept` or `explicit` operand. Such an expression is evaluated when
   the code is compiled or instantiated, not when it runs. In a function
   that is not a template this is found when the transform unit is
   compiled; in a template it fails the run that first instantiates it,
   and every later run that reaches the same instantiation fails the same
   way.
4. Feature tests (§8.2) are macros, so that they can be used in all of
   those places.

Kiln enforces 2 and 3 (`spec/host-calls.md` §4, `spec/eval-session.md`
§6): the only handler that reaches the subject is the one given to a run,
and nested evaluations have none. Every case is a diagnosed failure,
never undefined behaviour.

### 2.7 Determinism

The results of a run (§2.8) are a function of the subject unit and the
`TransformId`. To that end:

1. Every sequence a query returns has a specified order (unit order unless
   stated). No order depends on a hash, an address or a thread.
2. The numeric value inside an `info`, `range`, `code` or `group` is not
   specified and not observable except through `==`.
3. No query returns the time, an environment variable, a host path, a
   process identifier or anything else that differs between two machines
   holding the same subject. Version 0 has no query that returns a path.
4. Effects are write-only. No query's answer changes because an effect was
   recorded.
5. The text of `display_string_of` and of `error::message` is not
   specified, and is still the same for the same subject unit and
   `TransformId`.
6. A transform that reflects on its own types with `<meta>` is outside
   this guarantee until Kiln keys reflection queries by content
   (`docs/design/notes/kiln-landed-2026-11.md` §4.5).

### 2.8 The result of a run

A run **completes** or **fails**.

| Failure | Cause |
|---|---|
| `uncaught` | an exception left `transform()`; for a `slip::error`, the failure it reports (§4) is part of the diagnostic |
| `not-constant` | the evaluation did something that is not a constant expression (a null dereference, an out-of-bounds read, a failed instantiation, §2.6 rule 3) |
| `step-budget`, `memory-budget`, `depth-limit` | §2.5 |
| `host-failure` | the host could not continue (an internal error: the host's own error, a panic, Kiln's stack guard, a failure Kiln reports that the host does not know). Never caused by a transform. The compiled unit is not run again |

1. A failed run has no effects: every edit, report and declared change it
   requested is discarded. What is recorded for the subject unit is the
   failure and its diagnostics.
2. A completed run's effects are the **run output**, §7.6.
3. **Diagnostics to the author.** A failure is reported with the kind
   above, the location in the transform's source where it arose, the call
   stack of the evaluation as Kiln gives it, and the subject unit. For
   `uncaught` with a `slip::error` the report adds the function that
   refused, its `errc`, its message, and the place in the subject that the
   offending value denotes, if it denotes one. The same failure in many
   subject units is shown once with a count and one example unit.
   **The refusal reported** is that of the thrown object itself: since
   WP-148 (using Kiln WP-2480, `RunError::Uncaught`'s class entity and
   frozen value), the host matches the `slip::v0::error` class entity
   declared under `<resource>/include` — either directly or as a direct
   or virtual base subobject of a derived class — and reads its failure
   ordinal `__n` to look up that refusal in the run's failure table. A
   class named `error` in another namespace has no refusal; rethrowing an
   older `slip::error` after a newer refusal reports the older refusal;
   and throwing a class derived from `slip::error` carries its base's
   refusal (unless ambiguous across distinct `slip::error` subobjects
   holding different ordinals, in which case no refusal is attached). The
   message is never parsed out of Kiln's rendering.
4. A subject unit whose run failed has not been examined. Slip must not
   apply the edits of a Slip run in which a run failed unless told to.
   Such a Slip run is at best `verified_with_residue`
   (`spec/edits.md` §8.5), which is written to the tree or to a patch
   only under `--allow-errors`; without the option nothing is applied.
   An `error` report (§7.4 rule 2) has the same effect and the same
   option. The exit status is `spec/edits.md` §10.5's: 1 in both cases,
   written or not.

## 3. The intrinsic layer (L0)

L0 is one primitive and a table. It is private: this section binds a host
and the header shipped with it, and promises a transform nothing.

### 3.1 The primitive

Every host function reaches the host through Kiln's
`__builtin_kiln_host_call` (Kiln `spec/host-calls.md` §1):

```
result = call(op, in[0..n_in), bin[0..n_bin), out[0..cap_out), bout[0..cap_bout))
```

- `op`: the operation number (§3.2).
- `in`: unsigned 64-bit integers: handles (§3.4) and small numbers.
- `bin`: at most one text argument, as bytes. No terminator.
- `out`, `bout`: where the host writes integers and bytes.
- `result`: one unsigned 64-bit word (§3.3).

### 3.2 Operations

"V" and "B" are the result conventions of §3.3. An argument written `r` is
a range: two integers, the file handle and `lo << 32 | hi`.

| Op | Name | `in` | `bin` | Result |
|---|---|---|---|---|
| 2 | `error_message` | failure ordinal | | B: bytes, the message |
| 16 | `lookup` | | qualified name | B: integers, entities |
| 17 | `kind` | value | | V: kind bits (§3.4) |
| 18 | `identifier_of` | value | | B: bytes |
| 19 | `display_string_of` | value | | B: bytes |
| 20 | `parent_of` | entity | | V: entity or 0 |
| 21 | `parameters_of` | function | | B: integers, entities |
| 22 | `declarations_of` | entity | | B: integers, declarations |
| 23 | `entity_of` | declaration | | V: entity or 0 |
| 24 | `lookup_in` | scope | identifier | B: integers, entities |
| 32 | `references_to` | entity | | B: integers, references |
| 33 | `referent_of` | reference | | V: entity |
| 34 | `name_range_of` | declaration or reference | | B: a range (two integers) or nothing |
| 35 | `extent_of` | any value but an entity | | B: a range or nothing |
| 36 | `source_text_of` | `r` | | B: bytes |
| 37 | `is_editable` | `r` | | V: 0 or 1 |
| 48 | `calls_to` | function | | B: integers, expressions |
| 49 | `callee_of` | call | | V: entity |
| 50 | `callee_reference_of` | call | | V: reference |
| 51 | `arguments_as_written` | call | | B: integers, expressions |
| 64 | `code_text` | | text | V: code |
| 65 | `code_spell` | entity | | V: code |
| 66 | `code_copy` | `r` | | V: code |
| 67 | `code_cat` | codes, any number | | V: code |
| 68 | `code_identifier` | | identifier | V: code |
| 80 | `replace` | `r`, code, group | note | V: 0 |
| 81 | `new_group` | | | V: group |
| 82 | `report` | where-kind, a, b, severity | message | V: 0 |
| 83 | `expect_changed` | value | reason | V: 0 |
| 84 | `expect_renamed` | entity | new identifier | V: 0 |
| 96 | `syntax_of` | node | | V: the number of a `syntax` |
| 97 | `part_of` | node | | V: the number of a `part` |
| 98 | `parent_node_of` | node | | V: node or 0 |
| 99 | `children_of` | node | | B: integers, nodes |
| 100 | `children_in` | node, part number | | B: integers, nodes |
| 101 | `child_of` | node, part number | | V: node or 0 |
| 102 | `nodes_of` | syntax number, node or 0 | | B: integers, nodes |

For `report`, where-kind 0 is "no place" (a and b are 0), 1 is a value in
`a` (b is 0), 2 is a range in `a`, `b`. Any other where-kind, or a nonzero
integer the where-kind does not take, is `invalid_argument`.

For operations 96 to 102 a "node" argument is any value but an entity
(§6.9 rule 7), and a part or syntax number that this version does not have
is no error (§6.9, "Both enumerations are open").

The null handle is the empty code wherever a code is taken, and no group
wherever a group is taken. An operation whose result is the empty code
returns the null handle.

Operation numbers 0, 1 and 3 to 15 are reserved to the layer itself.

### 3.3 The result word

```
status = result >> 56                         0: the operation succeeded
status != 0:   result & (2^56 - 1) = the ordinal of this failure in the run (§3.5)
convention V:  result & (2^56 - 1) = the value
convention B:  result = n_bytes << 28 | n_ints         each below 2^28
```

**Convention B is count, then fill.** The host computes the whole answer.
If `n_ints <= cap_out` and `n_bytes <= cap_bout` it writes the answer and
returns the counts. Otherwise it writes nothing and returns the same
counts; the caller calls again with room. Every operation with convention
B is a query, and a query repeated in one run gives the same answer (§2.7),
so the second call is the first one with more room. An answer that
would have 2^28 integers or 2^28 bytes, or more, cannot be counted in
the word: the operation fails with `limit_exceeded` (§7.7).

### 3.4 Handles and kind bits

A handle is `tag << 48 | index` with an 8-bit tag and a 48-bit index, so it
fits the value of convention V. 0 is the null handle of every sort.

| Tag | Sort |
|---|---|
| 1 | entity |
| 2 | declaration |
| 3 | reference |
| 4 | expression |
| 5 | code |
| 6 | group |
| 7 | statement |
| 8 | clause |

A file handle is a nonzero 32-bit number; a range is a file handle and two
32-bit byte offsets.

The host validates every handle and range it is given: the tag, that the
index is one it issued in this run, and for a range that the file handle
is live and `lo <= hi <=` the file's length. It never trusts a value
because the header made it. That is all `code_copy`, `report`,
`source_text_of` and `is_editable` require of a range: only its bytes
matter to them. `replace` requires more (§7.3 rule 2).

Kind bits (the value of `kind`): bits 0 to 3, 6 and 7 are the sort
(entity, declaration, reference, expression, statement, clause; 4 and 5
stay 0); bits 8 to 13 are namespace, type,
function, variable, template, parameter; bit 16 is definition; bit 17 is
call. Other bits are 0.

### 3.5 Failures

1. A status is an `errc` of §4, or one of two values that only a malformed
   call can produce: 254, an operation number the host does not have, and
   255, arguments that do not fit the operation (a wrong `n_in`, text where
   none is taken).
2. A failed operation has no effect and writes nothing.
3. The host numbers the failures of a run from 1. `error_message` returns
   the text for an ordinal of this run, and fails with `invalid_argument`
   for any other number. The host keeps the text of the first 2^16
   failures of a run and of the most recent one (§7.7); for any other
   ordinal of the run `error_message` succeeds with the text
   `the text of failure <n> was not kept: a run keeps the text of its
   first 65536 failures and of its last`, `<n>` in decimal. What the host
   holds for the failures of a run is so bounded whatever the transform
   does (§2.5 rule 3); the ordinals and the statuses are not affected.
4. The host returns Kiln's handler error (which ends the evaluation and
   cannot be caught) only for `host-failure` (§2.8). Nothing a transform
   does, through L1 or by calling the primitive directly, may produce it.
5. A transform that calls the primitive directly is outside the contract
   of L1 and inside the guarantees of this section: it gets a status,
   never undefined behaviour and never access to anything L1 withholds.

### 3.6 Versioning the layer

1. An operation number is never given a different meaning, in any
   release. A retired operation's number stays retired.
2. An operation's `in`, `bin` and result convention never change. A
   change of shape is a new operation with a new number.
3. A new operation takes the next free number of its group (groups are
   the gaps in the table of §3.2 and have no meaning to the host).
4. Because the host accepts only its own headers (§2.2), rules 1 to 3 are
   not needed for correctness today. They are kept so that a host can
   later serve the headers of an earlier release, which is how a
   transform written for an old API level would keep its exact behaviour.

## 4. Errors

```cpp
enum class errc : unsigned {
  invalid_handle = 1, wrong_kind = 2, invalid_argument = 3,
  not_editable = 4, unsupported = 5, limit_exceeded = 6,
};
class error {
 public:
  constexpr errc code() const noexcept;
  consteval std::string message() const;
};
```

1. **Absence is a value.** A query that finds nothing returns a null
   `info`, a null `range` or an empty sequence. It does not throw.
2. **Misuse is an exception.** A host function that is given something it
   does not accept throws `slip::error`. The exception is an ordinary C++
   exception in constant evaluation: the transform may catch it and
   continue. Uncaught, it fails the run (`uncaught`, §2.8).
3. A function that throws has had no effect.

| `errc` | Thrown when |
|---|---|
| `invalid_handle` | an `info`, `code` or `group` that is null where a value is required, or was not produced by a host function in this run; a `range` that is null where one is required or does not lie in a file of the subject unit |
| `wrong_kind` | a live `info` of a sort or kind the function does not accept (§6 says which) |
| `invalid_argument` | text that is not what the function requires: a malformed qualified name, a new identifier that is not an identifier, an empty range given to `replace` |
| `not_editable` | `replace` on a range for which `is_editable` is false |
| `unsupported` | the request is meaningful and this version cannot serve it (each case is listed where it arises). A later version may serve it |
| `limit_exceeded` | a bound of §7.7 |

4. `errc` is open: a transform must not assume that a value it does not
   know cannot occur.
5. `error` is not derived from `std::exception`, so that the header needs
   nothing of the library's exception support in constant evaluation.
6. `message()` is a host function (§2.6). Its text is for a person.
7. The predicates of §6.2 accept every `info` the host gave, of any
   kind, and the null `info`, and never throw `wrong_kind`; a forged
   `info` is `invalid_handle`, as for every other function (§5.2 rule 2):
   a forged handle is a programming error of the transform, and a silent
   `false` would hide it.

Rejected: returning `std::expected` from every query (every call site pays
for an error that correct transforms never see, and absence already has a
value); a sticky error state that later calls inspect (it makes the
meaning of a call depend on earlier calls); `std::meta::exception` (it
ties the header to `<meta>` and to an error vocabulary Slip does not
control); ending the evaluation on misuse (a library of transforms could
not probe what a host supports).

## 5. Values

### 5.1 `info`

```cpp
class info {
 public:
  constexpr info() noexcept;                               // null
  friend constexpr bool operator==(info, info) noexcept;
  constexpr explicit operator bool() const noexcept;       // not null
};
```

An `info` denotes a piece of the subject unit. It has one of six
**sorts**:

| Sort | Denotes | Identity |
|---|---|---|
| entity | a namespace, type, function, variable, template, parameter, or another thing C++ gives a name or declares | the entity: all its declarations in the unit are one entity |
| declaration | one declaration of an entity, as written | that declaration |
| reference | one place where a name is written and denotes an entity; not a declaration's own name | that place |
| expression | one expression as written | that expression |
| statement | one statement as written (§6.9) | that statement |
| clause | one base specifier, member initializer, lambda capture, template argument or attribute as written (§6.9) | that clause |

1. The sort is a property of the value, asked with §6.2. It is not in the
   C++ type, so that later versions can add sorts and kinds without
   changing the type of any function.
2. Two `info` are equal exactly when they denote the same thing of the
   same sort. An entity is never equal to one of its declarations.
3. `info` has no ordering and no hash.
4. `info` is a class type and not a scalar. A consequence in Kiln today:
   the evaluator's cache of pure calls does not apply to functions that
   take or return an `info` (`kiln-landed-2026-11.md` §3.3). Nothing in
   this specification depends on that cache.

Rejected: `enum class info : unsigned long long` (a scalar, so Kiln's
cache would apply; but any integer converts to it with a cast, and the
language would give it relational operators whose results would expose
handle values); one class per sort (the set of sorts must be able to
grow, and typed views can be built on top in L2).

### 5.2 Lifetime and forged values

1. An `info`, `range`, `code` or `group` is meaningful only in the run
   whose host function returned it. A run cannot obtain one from another
   run (§2.4).
2. C++ lets a program build any bit pattern. A value the host did not
   issue in this run is refused with `invalid_handle` wherever a live
   value is required. If the forged bits happen to equal a live value's,
   it is that value. Neither case reaches anything the API does not
   already expose. A range is live when §3.4 accepts it; for `replace` it
   must also be one that a query returns (§7.3 rule 2).

### 5.3 Text and sequences

1. Text goes in as `std::string_view` and comes out as `std::string`. It
   is bytes: Slip does not transcode. Subject text is returned as the
   bytes of the file.
2. A sequence comes out as `std::vector<info>`, in unit order unless the
   function says otherwise, with no duplicate.

Rejected: returning `std::string_view` into storage the host promotes to
static (Kiln keeps such storage for the life of the session, so memory
would grow with the number of runs); a lazy range type (it would hold a
host-side cursor, and every `++` would be a host call).

### 5.4 `range`

```cpp
class range {
 public:
  constexpr range() noexcept;                               // null
  friend constexpr bool operator==(range, range) noexcept;
  constexpr explicit operator bool() const noexcept;        // not null
};
```

A non-null `range` is a file of the subject unit and a half-open run of
its bytes, as the file is spelled on disk.

A range is how the API connects syntax to text, and macros are why that
connection can fail. For a piece of syntax `X` (a name, an expression)
with token sequence `T(X)` after preprocessing:

| Tier | Condition | Range |
|---|---|---|
| 0 | there is a run of bytes `R` in a file, outside every macro argument, that translation turns into exactly `T(X)` | `R` |
| 1 | there is a run of bytes `R` inside one argument of one macro invocation written in a file, and one use of that argument in the expansion, such that `T(X)` is exactly what that use of `R` produced | `R` |
| higher | anything else: tokens from a macro's replacement list, tokens made by `##` or `#`, tokens that span an expansion boundary | none |

1. `name_range_of` and `extent_of` return `R` for tiers 0 and 1 and a null
   range otherwise. They never return an approximation.
2. In tier 0, `R` may contain whole macro invocations (the argument
   `MAX(a, b)` of a call written in file text has tier 0).
3. In tier 1, the same `R` is the range of each piece of syntax that each
   use of the argument produced. A transform that edits it requests the
   same edit once per use; identical requests are one edit (§7.6).
4. An edit to a tier 1 range also changes every other use of the
   argument, including a use by `#`. The API does not expose which uses
   exist. Verification sees the result.
5. A null range from these two functions means "not in tier 0 or 1" and
   nothing else; it is not an error.
6. `R` runs from the first byte of the first token to the last byte of
   the last token (or of the invocations that hold them, at tier 0); it
   holds no space or comment before or after them. When both rows hold
   (a span that is the whole expansion of an invocation, every token of
   which one argument produced: `foo` from `ID(foo)` with `#define
   ID(x) x`, or `a + ONE` from `ID(a + ONE)`), the range is tier 1's, the
   argument's bytes (WP-369; it was tier 0's, the invocation, from
   `spec/landed/api/WP-084.md` decision 3 until then). The range and its
   tier are Kiln's `PpRecord::written_range` and its place
   (`spec/edits.md` §2.2); a span Kiln does not answer (an expansion
   whose first or last token is not one the span can name: `F(, b)` and
   `F(b, )` with `#define F(x, y) x y` have only the argument's `b`; a
   whole invocation that runs `_Pragma` or reads `__COUNTER__`, whose
   bytes stand for more than the span) has no range. A tier-2 answer
   (bytes in a replacement list: `NAME` with `#define NAME foo`, `E()`
   with `#define E(...) 2 __VA_OPT__(+ __VA_ARGS__)`) is not a range of
   these two functions: they return a null range for it, as rule 5
   says. A `>` split off a `>>`, `>=` or `>>=` token to close a template
   argument list is located at that single byte (Kiln WP-2542,
   `Ast::split_greaters`; `spec/landed/exec/WP-148.md`).
7. `spec/macros.md` will define tiers for all of Slip. Until it is
   written this section is the definition for the API.

**A range holds no directive.** A run of bytes that contains a
preprocessing directive, or any part of a group a conditional skipped,
is not a range, whatever its tier: `f(1,` newline `#ifdef X` … `#endif`
newline `)` has tokens that a run of file bytes produces, but replacing
that run deletes the text of the other configuration, and no observer
of this configuration can see that. `name_range_of` and `extent_of`
return a null range for it (`spec/edits.md` §2.3, reason `directive`).
A range inside one group of a conditional is a range.

Version 0 has no operation that builds a range from offsets, widens one
or splits one. A later operation that builds or splits a range computes
the tier of the new range; it never inherits the tier of the range it
came from.

### 5.5 As written and as resolved

Every piece of syntax has two views, and each function names the one it
gives:

| As written (what to edit) | As resolved (what it means) |
|---|---|
| a reference; `callee_reference_of`; `arguments_as_written`; `name_range_of`; `extent_of`; `source_text_of` | `referent_of`; `callee_of`; `entity_of`; `parent_of`; the kind predicates |

`referent_of` and `callee_of` return the entity after lookup and overload
resolution: for a call of a function template, the specialisation that was
called; for a member of a class template instantiation, the instantiated
member. Such an entity has no written declaration. Its **origin** is the
written entity it comes from: the template, or the member of the template.
`references_to(e)` and `calls_to(e)` match by origin: a reference whose
referent's origin is `e` is a reference to `e`.

The origin is one function, Kiln's `slip_kiln::written::origin`, so that
the native rename, the host and verification cannot disagree about it:
a specialisation's origin is its template, whether it is implicit,
explicitly instantiated or an **explicit specialisation** (`template <>
void f<int>(int)`, `template <> void S<int>::g()`, `template <> int
v<int>`); a member of an instantiated class's is the member of the
template it was instantiated from; repeated until neither applies. So a
use that resolves to an explicit specialisation is a reference to the
template. A member that only an explicit specialisation of a class
template declares comes from no member of the template: it is its own
origin.

## 6. Queries

In this section "throws `X`" means `slip::error` with that `errc`. Every
function throws `invalid_handle` for a null or forged argument unless it
says otherwise; that is not repeated.

### 6.1 `lookup`

```cpp
consteval std::vector<info> lookup(std::string_view qualified_name);
consteval std::vector<info> lookup(info scope, std::string_view identifier);
```

Returns the entities declared with that name in the subject unit, in unit
order of their first declarations. The second form is rule 8.

1. Grammar: `::`, or an optional leading `::` followed by identifiers
   separated by `::`. An identifier is a C++ identifier in the encoding of
   the source. Anything else throws `invalid_argument`: template
   arguments, operator names, whitespace.

   **What version 0 takes for an identifier** (here and wherever an
   operation takes one, §7.5 rule 3). The text must be UTF-8. A
   component is *plain* when it is not empty, each of its bytes is an
   ASCII letter, an ASCII digit or `_`, its first is not a digit, and it
   is not a keyword or an alternative token of the C++26 working draft
   (`class`, `operator`, `and`; the identifiers with special meaning,
   `final`, `override`, `import`, `module`, are identifiers). The
   checks, in order, over the whole text:
   - text that is not UTF-8: `invalid_argument`;
   - a component that no answer to the open question below could make
     an identifier: one that is empty, or whose first byte is an ASCII
     digit, or that is a keyword or an alternative token, or that has an
     ASCII byte other than a letter, a digit, `_` and `$` (`a b`, `é b`,
     `1é`): `invalid_argument`, whatever the other components are;
   - otherwise, a component with `$` or with a code point outside
     ASCII (`a$`, `é`): `unsupported`. Version 0 does not decide whether such a
     component is an identifier (the front end accepts `$` as an
     extension, and which code points an identifier may hold is a table
     the host does not carry): it refuses rather than guess, whether or
     not the source could spell it ("Open questions" 5).
2. `::` alone names the global namespace.
3. Matching is by declaration, not by C++ name lookup. The name is walked
   from the global namespace. A component names every entity declared
   with that identifier as a member of a scope reached so far, where the
   members of a scope include the members of the scopes it contains
   transparently, at any depth: its inline namespaces, its unnamed
   namespaces, its unscoped enumerations, its anonymous unions and
   anonymous structs. A function or class first declared by a friend
   declaration is a member of the innermost enclosing namespace
   ([namespace.memdef]/3), wherever the befriending class is defined.
4. Scopes are namespaces, classes, enumerations, and class templates (the
   members of the primary template's definition). A typedef name for
   linkage purposes ([dcl.typedef]/9: `typedef struct { int m; } T;`)
   names its unnamed class as a scope: `T::m` is found, and `T` itself is
   the typedef.
5. Not followed: using-declarations, using-directives, namespace aliases,
   type aliases as scopes (other than rule 4's), base classes. A
   using-declaration and a namespace alias are found as themselves, under
   their own name, and satisfy no kind predicate of §6.2 but `is_entity`.
   Not found: specialisations (explicit, partial, and instantiations
   explicit or implicit) and their members, template parameters, entities
   declared in a function body, entities with no written declaration.
6. The result holds every entity so named: each function of an overload
   set is one entity, and a function template is one entity.
7. A name nothing matches returns an empty sequence.
8. **Lookup in a scope.** `lookup(scope, identifier)` returns the
   entities that rule 3 finds for `identifier` as a member of `scope`,
   in the order of the head: what `lookup(q + "::" + identifier)` gives
   when `q` is a qualified name that reaches `scope` alone, and the same
   for a scope that no qualified name reaches (an unnamed namespace, an
   unnamed class). A
   scope is what rule 4 walks into (a namespace, the global one
   included, a class, a class template, an enumeration, a typedef name
   for linkage purposes), and also a specialisation of a class template
   or a member class of one (rule 5 does not find these by a qualified
   name; here the scope is given). Such a scope has the members **written
   in the definition it comes from**:
   - an explicit specialisation, and a partial specialisation: its own
     definition;
   - an instantiation, implicit or explicit (`template struct X<char>;`):
     the definition it was instantiated from, which is the primary
     template's, a partial specialisation's (for `W<int*>` from
     `template <class T> struct W<T*>`, the partial's members, not the
     primary's) or, for a member class of an instantiated class template
     (`O<int>::I`), the member class of the template; repeated as §5.5's
     origin is, so a member class of a member class comes from the
     template's;
   - a specialisation that is named and never instantiated (`N<int>*`)
     has no definition, and nothing is found in it, as in a class
     declared and not defined.

   The entities found are the written ones (the template's members, not
   the instantiation's), so that at a call `w.f()` with `W<int> w`,
   `lookup(parent_of(referent_of(r)), "g")` is the template's `g`, and
   `spell` of it at the call's name range is a sibling of the referent's
   origin (§7.2 rule 1). Rules 5 to 7 hold otherwise. The checks, in order: `invalid_handle` for a null or
   forged `scope`; `wrong_kind` if `scope` is not an entity or is an
   entity that is no scope; for `identifier`, `limit_exceeded` above
   §7.7's bytes in one identifier argument, then rule 1 for one
   component (`invalid_argument`, or `unsupported` for `$` and non-ASCII
   code points). A transform that has an entity and wants "the same
   scope, another name" asks `lookup(parent_of(e), n)`; it does not take
   a qualified name apart.

This is decision D2 of the design: a transform names the subject by
strings, because the subject's names do not exist in the transform unit.

### 6.2 Sorts and kinds

```cpp
consteval bool is_entity(info);      consteval bool is_declaration(info);
consteval bool is_reference(info);   consteval bool is_expression(info);
consteval bool is_statement(info);   consteval bool is_clause(info);
consteval bool is_namespace(info);   consteval bool is_type(info);
consteval bool is_function(info);    consteval bool is_variable(info);
consteval bool is_template(info);    consteval bool is_parameter(info);
consteval bool is_definition(info);  consteval bool is_call(info);
```

1. Each returns false for a null `info`, and throws `invalid_handle` only
   for a forged one.
2. Exactly one of the six sort predicates is true of a live `info`.
3. The kind predicates are true only of entities:

   | Predicate | True of |
   |---|---|
   | `is_namespace` | a namespace, the global one included |
   | `is_type` | a class, an enumeration, a type alias |
   | `is_function` | a function, member functions included; not a function template |
   | `is_variable` | a variable or a data member; not a parameter |
   | `is_template` | a template of any kind |
   | `is_parameter` | a function parameter |

   An entity may satisfy none of them (an enumerator, a concept). Later
   versions add predicates; they do not change these.
4. `is_definition` is true of a declaration that is a definition
   ([basic.def]). `is_call` is true of a call expression in the sense of
   §6.7.

### 6.3 Names

```cpp
consteval std::string identifier_of(info);
consteval std::string display_string_of(info);
```

1. `identifier_of` of an entity or a declaration is the identifier the
   entity is declared with; of a reference, the identifier written there.
   It is empty when the name is not an identifier (an operator, a
   constructor, a destructor, a conversion function, an unnamed entity).
   It throws `wrong_kind` for an expression, a statement or a clause.
2. `display_string_of` accepts every live `info` and returns a description
   for a person. Its text is not specified. A transform must not parse it,
   compare it or put it into code.

### 6.4 Structure

```cpp
consteval info parent_of(info entity);
consteval std::vector<info> parameters_of(info function);
consteval std::vector<info> declarations_of(info entity);
consteval info entity_of(info declaration);
```

1. `parent_of`: the entity whose scope the entity is a member of: a
   namespace, a class, an enumeration (for an enumerator), a function (for
   a parameter). Inline and unnamed namespaces are parents like any other.
   Null for the global namespace. Throws `wrong_kind` for another sort.
2. `parameters_of`: the parameters, in order, of a function, a function
   template, or one declaration of either. An ellipsis is not a
   parameter. Throws `wrong_kind` otherwise. For an entity the parameters
   are those of its first declaration in unit order (provisional, §8.4);
   the number of parameters is not provisional.
3. `declarations_of`: the declarations of the entity that are written in
   the subject unit, in unit order: every redeclaration and the
   definition; for a namespace, each of its bodies. Empty for an entity
   with no written declaration. Throws `wrong_kind` for another sort and
   `unsupported` for a parameter.
4. `entity_of`: the entity a declaration declares. Null for a declaration
   that declares none, which only the written tree returns (§6.9): a
   `static_assert`, a template's parameter, an access specifier. Throws
   `wrong_kind` for another sort.

### 6.5 References

```cpp
consteval std::vector<info> references_to(info entity);
consteval info referent_of(info reference);
```

1. `references_to(e)`: every reference in the subject unit whose
   referent's origin (§5.5) is `e`, in unit order. Throws `wrong_kind` for
   another sort.
2. `referent_of(r)`: the entity the reference denotes, as resolved. Never
   null. Throws `wrong_kind` for another sort.
3. **What is a reference in version 0.** A name written in one of these
   roles, when it was resolved while the unit was parsed:

   | Role | Example (the bracketed name) |
   |---|---|
   | expression name | `[f](x)`, `&[g]`, `[Enumerator]`, a lambda capture |
   | member name | `a.[m]`, `p->[m]()` |
   | qualifier component | `[a]::[b]::c` |
   | type name | `[T] x;`, `new [T]`, a return or parameter type |
   | template name | `[vector]<int>` |
   | base specifier | `struct D : [B]` |
   | member initialiser | `D() : [B](1), [m](2)` |

4. **What is not yet a reference.** These are written names that denote
   entities and that version 0 does not return:

   | Not returned | Feature test that will announce it |
   |---|---|
   | the name in a using-declaration, a using-enum-declaration (`using enum [n]::[E];`) or a using-directive, a namespace alias's target, the qualifier of a declarator (`void [A]::f()`), an elaborated reference that declares (`class [X];`, `friend struct [S];`), an explicit specialisation's target, a concept name, a designator | `__slip_lib_meta_declarative_references` |
   | a name in a template that is resolved only when the template is instantiated | `__slip_lib_meta_dependent_references` |
   | a name that reached the unit through a precompiled header or a module | `__slip_lib_meta_imported_references` |

   Only the names of the first row's contexts are left out: a template
   argument written inside one (`template <> int n::W<[n::A]>::k`) is a
   type name of rule 3 and is returned. An elaborated type specifier that
   does not declare (`struct [S] *p;`) is a type name.

5. **Coverage only grows.** A later version returns everything this one
   returns, and more. A transform that edits every reference it is given
   and declares the change (§7.5) is checked by verification, which is
   what catches the references it was not given: the post-image no longer
   resolves, or resolves differently.
6. The host counts the unresolved names in the unit that are spelled
   like an entity given to `references_to` or `calls_to`, and puts the
   count in the run output (§7.6), so that a report can say how much was
   not examined. Precisely: the identifiers (§6.3) of the entities given
   to a call of either operation that succeeded form a set; the count is
   the number of unresolved names of the unit whose identifier is in the
   set. A name is counted once, however many entities of the set share
   its identifier (the functions of an overload set) and however often
   or in whatever order the operations were called. An entity whose
   identifier is empty adds nothing. When the subject cannot tell which
   names are unresolved (§6.8), the counter is absent, not zero.

### 6.6 Ranges and text

```cpp
consteval range name_range_of(info declaration_or_reference);
consteval range extent_of(info reference_or_node);
consteval std::string source_text_of(range);
consteval bool is_editable(range);
```

1. `name_range_of(declaration)`: the identifier token that is the
   declaration's own name. `name_range_of(reference)`: the identifier
   token of the name, without qualifier and without template arguments.
   Null if the name is not an identifier or is not in tier 0 or 1 (§5.4),
   and when the token's bytes are not the identifier: a name written
   with a universal-character-name or a line splice. Null too for a
   declaration whose own name the host cannot tell exactly.
   Throws `wrong_kind` for an entity or an expression.
2. `extent_of(reference)`: from the first token of the reference's
   qualifier (a leading `::` included) to the last token of its name.
   Template arguments after the name are not part of it; `typename` and
   `template` keywords before it are not part of it. For an unqualified
   reference it equals `name_range_of`, except that it is also non-null
   for a name that is not an identifier and for one written with a
   universal-character-name or a line splice: its extent is exact, its
   name range null. A reference that is the whole expansion of a macro
   invocation has the range §5.4 rule 6 gives: `foo` from `ID(foo)` is
   the argument's `foo`, at tier 1, as extent and name range; `foo` from
   `#define NAME foo` is in a replacement list, so both are null.
3. `extent_of(expression)`: from the first token of the expression to its
   last.
4. `extent_of` returns null when the tokens are not in tier 0 or 1, and
   also when the host cannot establish the first or last token exactly. It
   never returns a range that might be too short or too long. It throws
   `wrong_kind` for an entity. For a declaration, a statement and a clause
   see §6.9 rule 6.
5. `source_text_of(r)`: the bytes of `r`. Throws `invalid_handle` for a
   null range.
6. `is_editable(r)`: true exactly when `r` is not null and its file is
   one the Slip run may edit: an **owned** file of the request's
   ownership (`spec/edits.md` §2.1, path prefixes given to the
   command). It is false in a read-only file and in a **rebuilt** one
   (the build writes that file; `replace` there throws
   `not_editable`). It says nothing about whether an edit in an
   owned file would be accepted by reduce.

### 6.7 Calls

```cpp
consteval std::vector<info> calls_to(info function);
consteval info callee_of(info call);
consteval info callee_reference_of(info call);
consteval std::vector<info> arguments_as_written(info call);
```

1. A **call** is a written postfix expression `callee ( arguments )` whose
   callee, with any parentheses around it removed, is a reference in the
   role of an expression name or a member name: `f(x)`, `N::f(x)`,
   `(f)(x)`, `a.f(x)`, `p->f(x)`, `C::f(x)`.
2. Not calls in version 0: a use of an overloaded operator written as an
   operator; a construction (`T(x)`, `T{x}`, `T v(x)`); a call through a
   pointer, a reference or an object with `operator()`; a call whose
   callee is a dependent name; a call inside an instantiation (the call
   written in the template is the call).
3. `calls_to(f)`: every call in the subject unit whose `callee_of`'s
   origin is `f`, in unit order. `f` is a function or a function
   template; otherwise `wrong_kind`.
4. `callee_of(call)`: the function called, as resolved.
   `callee_reference_of(call)`: the reference of rule 1; never null.
5. `arguments_as_written(call)`: the expressions written between the
   parentheses, in order. A default argument is not written and is not
   included. The object of `a.f(x)` is not an argument, nor is the object
   of a function with an explicit object parameter, written before the
   callee or implicit (`f(x)` in a member function). A pack expansion
   `args...` is one written argument.
6. These three throw `wrong_kind` for an `info` that is not a call.
7. A reference to a function that is not the callee of a call (`&f`, `f`
   passed as an argument) is in `references_to(f)` and in no call. A
   transform that must handle every use compares the two (§10.1).
8. Every expression of rule 1's shape in the subject unit is a call or is
   counted (`api.calls_without_reference`, and the count of those not
   written `callee ( … )`: a conversion function's implicit call, a
   user-defined literal); no test of position drops one. The unit's
   expressions include those of a template's head, of types as written
   (`decltype`, template arguments, `noexcept`, bases, an alias's target,
   an enumeration's base, `explicit(…)`, the types a type trait, `typeid`,
   a cast or `sizeof` names) and of the attributes `alignas`,
   `assume`, `enable_if` and `diagnose_if`. A member named after
   `template` (`d.template t<int>()`) is a call. A destructor called by
   name (`p->~D()`) is counted without a reference in version 0; a
   pseudo-destructor call calls no function. Holes of version 0: a call
   in an array bound written in a declarator (`int a[f(2)]`,
   `sizeof(int[f(3)])`) or in a non-type argument of a partial
   specialization (`struct P<T, f(1)>`), whose expression Kiln does not
   keep, and a call
   in the arguments of any other attribute.

### 6.8 What Kiln provides for each query

Not normative; `kiln-landed-2026-11.md` has the detail and the places.

| Query | Answered from, on Kiln main | Missing |
|---|---|---|
| `lookup`, kinds, `identifier_of`, `parent_of`, `parameters_of`, `declarations_of`, `entity_of` | the declaration arena and its redeclaration chains | nothing |
| `display_string_of` | the names `slip_digest` already renders | nothing |
| `references_to`, `referent_of` | the written-reference table, stages 1 and 2 | a switch that records without printing; stages 3 to 5 for the rows of §6.5 rule 4 |
| `name_range_of`, `extent_of` of a reference | the entry's `range` and `qualifier` chain; where the chain's head starts (`global_colon`, `specifier_lo`) and an entry's `tilde` (WP-216); the source manager's expansion records | the end of a token after the unit is built |
| `calls_to`, `callee_of`, `arguments_as_written` | a walk of the written declarations' bodies | nothing |
| `callee_reference_of` | joining the callee's location to an entry's `range` | a statement in Kiln's specification that the two are equal |
| `extent_of` of an expression | `Ast::begin_loc`, `Ast::end_loc` | an end that is exact or absent for every expression kind |
| `source_text_of`, `is_editable` | the source manager; Slip's own ownership | nothing |
| `syntax_of`, `part_of`, `parent_node_of`, `children_of`, `child_of`, `nodes_of` | the declaration, statement and expression arenas; the declaration-extent, statement-extent and clause-extent tables | the named gaps of §6.9 |
| tier 1 ranges | the source manager's expansion records (argument or body) | which other uses an argument has (not needed by version 0) |

### 6.9 The written tree

```cpp
enum class syntax : unsigned;   // what a node is
enum class part : unsigned;     // which part of its parent a node is

consteval syntax syntax_of(info);
consteval part part_of(info);
consteval info parent_node_of(info);
consteval std::vector<info> children_of(info);
consteval std::vector<info> children_of(info, part);
consteval info child_of(info, part);
consteval std::vector<info> nodes_of(syntax, info within = {});
consteval range extent_of(info reference_or_node);
consteval bool is_editable(info reference_or_node);
```

1. **A node** is an expression, a statement, a declaration or a clause
   written in one place of the subject unit. A clause is a base specifier,
   a member initializer, a lambda capture, a template argument or an
   attribute. The nodes of a unit form a forest: a declaration of the
   unit's own scope has no parent, every other node has exactly one. What
   the compiler adds is not a node: an implicit conversion, an implicit
   `this`, a default argument that is used, a defaulted function's body,
   the range variables of a `for`. What an instantiation makes is not a
   node: a template has the nodes of its pattern, once, however often it
   is instantiated. A node is one `info` however it is reached: the call
   `calls_to` returns, the argument `arguments_as_written` returns and the
   child `children_of` returns are equal when they are one expression.
2. **`syntax_of(n)`**: what `n` is, from the first table below.
   `syntax::none` for an `info` that is not a node: a reference, and an
   expression or a declaration the tree does not hold.
3. **`parent_node_of(n)`** and **`part_of(n)`**: the node `n` is a part
   of, and which part. Null and `part::none` when it has no parent. Of a
   reference, `parent_node_of` is the `name` or `member_access` node that
   writes it, null for a reference written elsewhere (a type name, a
   qualifier, a base); its `part_of` is `part::none`.
4. **`children_of(n)`**: the nodes whose parent is `n`, in source order:
   the order of their tokens after preprocessing.
   `children_of(n, p)`: those of them that are part `p`. `child_of(n, p)`:
   the one node that is part `p`; null when there is none, and null when
   `p` is a part a node may have several of (`arguments` and the values
   after it), even when there is one. A part that is not written gives
   null or an empty list, never an error. The operands of an operator are
   `left` and `right`, whether it is overloaded or not.
5. **`nodes_of(s)`**: every node of the unit whose `syntax_of` is `s`, a
   node before its children, siblings in source order.
   `nodes_of(s, within)`: those in the subtree of the node `within`,
   `within` itself included; the whole unit for a null `within`. Every
   node of the unit is in the answer for exactly one value of `syntax`.
   For `syntax::none` the answer is empty.
6. **`extent_of(n)`**: from the first byte of the node's first token to
   the last byte of its last token, under §5.4 and §6.6 rule 4: null when
   the tokens are not one run of bytes of one file, and when the front end
   has no exact record of them. Never an approximation.
   - A statement includes its `;`, a declaration too when it has one. An
     attribute-specifier before a statement is not in the statement's
     extent (gap 6); one before a declaration is in the declaration's.
   - A declaration that is the only one its tokens declare has all of
     them. Of several (`int a = 1, *b;`, `struct S {} s;`) each has the
     part that is its own: `a = 1`, `*b`, `struct S {}`, `s`.
     **Provisional** (§8.4).
   - The extents of `n`'s children that have one, attributes excepted, lie
     inside the extent of `n` when it has one, in order and without
     overlap. Except where one invocation or one file gives several of
     them: nodes written in the arguments of one macro invocation may have
     the same bytes, when the replacement list uses an argument twice, and
     need not be in the arguments' order; a file entered several times
     gives its bytes each time.
   - A node written wholly inside one argument of a macro invocation has
     the argument's bytes. One with tokens of a replacement list has no
     extent, unless it is the whole of an invocation written in a file
     and holds an argument's tokens too (tier 0: `NEG(a)` with `#define
     NEG(x) -x`; not `TWO` with `#define TWO 2`, §5.4 rule 6). A node that holds a preprocessing directive has none: a
     body with an `#if` or an `#include` in it.
7. **`is_editable(n)`** is `is_editable(extent_of(n))` (§6.6 rule 6): one
   range of one file Slip may edit. It says nothing about whether an edit
   is accepted. **Errors**: every function here except `nodes_of` throws
   `invalid_handle` for a null `info` and `wrong_kind` for an entity, as
   does `nodes_of` for a `within` that is an entity.
8. **Templates. Provisional** (§8.4). A declaration with a template head
   is one of two shapes. A `template_declaration` has the head's
   parameters as `template_parameters`, its requires-clause as
   `condition`, and what it templates as `inner`: a
   `function_declaration`, a `class_definition`, and so on, with all its
   own parts. The other shape is the plain declaration.

   | Written | Node | Extent | Extent of `inner` |
   |---|---|---|---|
   | a class template, also a member | `template_declaration` | the whole, from `template` | exact: from the class-key to the `;` |
   | a function, variable or alias template, also a member | `template_declaration` | the whole | null (gap 5) |
   | a friend class or function template | `template_declaration` | the whole | null (gap 5) |
   | a member template defined out of its class template, `template <class T> template <class U> void X<T>::m(U) {}` | `template_declaration`; `template_parameters` are the innermost head's | the whole, from the first `template` | as above, by what it is |
   | a member that is no template defined out of its class template, `template <class T> void X<T>::p() {}` | the plain declaration, without `template_parameters` (gap 7) | the whole, from `template` | no `inner` |
   | a partial specialisation | the plain declaration, with `template_parameters` and `template_arguments` | the whole, from `template` | no `inner` |
   | an explicit specialisation | the plain declaration, with `template_arguments` | the whole, from `template` | no `inner` |
   | an explicit instantiation | `other_declaration`, with `template_arguments` and nothing else | the whole | no `inner` |
   | a concept | `template_declaration` whose `initializer` is its constraint | the whole | no `inner` |

   An `inner` node of rows 2 and 3 answers no extent and is not editable
   also where the front end's record happens to be exact, because the API
   cannot tell those from the others. Its parts are not affected: the
   parameters, the body and the member initializers of a function
   template's `inner` have their exact extents.
9. **What is not a node in this version**, and gives no error: a type and
   its parts, a declarator, a nested-name-specifier, a macro definition or
   invocation, a comment, a directive; the name of a structured binding
   (the declaration is one `other_declaration`); a designator (`.x = 1`
   has the node `1`); the braces of `T{...}` (the arguments are the
   construction's own). A class or an enumeration that an
   elaborated-type-specifier declares in passing (`struct S *p;`) is part
   of that type, and not a node. A class an alias-declaration defines
   (`using A = struct { int m; };`) is its `inner`.

**The values of `syntax`** and the parts each has. A node may have any of
its parts missing. Every declaration and statement, a lambda and a base
specifier may also have `attributes`.

| Value | Node | Parts |
|---|---|---|
| 1 `name` | `x`, `N::x`, `f<int>`, a member named without its object | `template_arguments` |
| 2 `member_access` | `o.m`, `p->m` | `object`, `template_arguments` |
| 3 `call` | `f(a)`, `o(a)`; `T(a)` of a dependent callee | `callee`, `arguments`; `object` when the function has an explicit object parameter and the object is written |
| 4 `construction` | `T(a, b)`, `T{a}`, `(T){a}`; the initializer of `T v(a)`, `T v{a}`, `new T(a)`, `: m(a)` when a constructor is called | `arguments` |
| 5 `literal` | `1`, `'c'`, `"s"`, `true`, `nullptr`, `1_km` | |
| 6 `unary` | `-a`, `*p`, `i++`, overloaded or not | `operand` |
| 7 `binary` | `a + b`, `a == b`, `a, b`, `o->*m`, overloaded or not | `left`, `right` |
| 8 `assignment` | `a = b`, `a += b`, overloaded or not | `left`, `right` |
| 9 `conditional` | `a ? b : c`, `a ?: c` | `condition`, `then_branch`, `else_branch` |
| 10 `cast` | `(T)a`, `static_cast<T>(a)`, `int(a)` | `operand` |
| 11 `subscript` | `a[i]`, overloaded or not; the object is the one written first | `object`, `arguments` |
| 12 `lambda` | `[c](int a) { … }` | `captures`, `template_parameters`, `parameters`, `body`; `condition` the head's requires-clause, `operand` the trailing one |
| 13 `parenthesized` | `(a)` | `operand` |
| 14 `braced_list` | `{1, 2}` that is not a construction's | `arguments` |
| 15 `new_expression` | `new (p) T[n]{…}` | `arguments` (the placement), `operand` (the bound), `initializer` |
| 16 `delete_expression` | `delete p` | `operand` |
| 17 `this_expression` | `this` | |
| 18 `throw_expression` | `throw a` | `operand` |
| 19 `size_query` | `sizeof a`, `sizeof(T)`, `alignof(T)`, `sizeof...(P)` | `operand` when it is an expression |
| 20 `other_expression` | any other expression, now or later | `arguments` or `operand`; a requires-expression: `parameters`, `arguments`; a statement-expression: `body` |
| 21 `compound` | `{ … }` | `statements` |
| 22 `if_statement` | | `init`, `condition` (an expression or a `variable_declaration`), `then_branch`, `else_branch` |
| 23 `switch_statement` | | `init`, `condition`, `body` |
| 24 `case_label` | `case 1: s`, `case 1 ... 3: s`, `default: s` | `left`, `right`, `body` |
| 25 `while_statement` | | `condition`, `body` |
| 26 `do_statement` | | `body`, `condition` |
| 27 `for_statement` | | `init`, `condition`, `increment`, `body` |
| 28 `range_for_statement` | | `init`, `variable`, `operand` (the range), `body` |
| 29 `return_statement` | | `operand` |
| 30 `break_statement`, 31 `continue_statement` | | |
| 32 `goto_statement` | | `operand` of `goto *p` |
| 33 `label` | `l: s` | `body` |
| 34 `expression_statement` | `a;` | `operand` |
| 35 `declaration_statement` | `int a, b;` in a block | `declarators` |
| 36 `try_block` | a function's too | `member_initializers` (of a constructor's), `body`, `handlers` |
| 37 `handler` | `catch (E e) { … }` | `variable`, `body` |
| 38 `null_statement` | `;` | |
| 39 `other_statement` | any other statement, now or later | by its form |
| 40 `namespace_definition` | | `members` |
| 41 `function_declaration` | also a definition, a member, a deduction guide | `operand` (of `explicit(…)`), `template_arguments`, `parameters`, `condition` (the trailing requires-clause), `statements` (its contracts), `member_initializers`, `body` |
| 42 `variable_declaration` | not of a class | `template_arguments`, `initializer` |
| 43 `member_declaration` | a data member, static or not | `operand` (a bit-field's width), `initializer` |
| 44 `class_definition` | also a union | `template_parameters`, `template_arguments`, `bases`, `members` |
| 45 `enum_definition` | | `enumerators` |
| 46 `alias_declaration` | `using A = T;`, `typedef T A;` | `inner` (rule 9) |
| 47 `using_declaration`, 48 `using_directive`, 49 `namespace_alias` | | |
| 50 `template_declaration` | | rule 8 |
| 51 `parameter_declaration` | of a function or a template | `initializer`; of a template template parameter, `template_parameters` |
| 52 `enumerator` | | `initializer` |
| 53 `other_declaration` | any other declaration, now or later: a class or an enumeration declared and not defined, a `static_assert`, an access specifier, a friend that declares nothing, a linkage specification | `members`, `condition`, `operand`, `template_parameters`, by its form |
| 54 `member_initializer` | `m(1)`, `B{2}` | `arguments` in a template, `initializer` elsewhere |
| 55 `base_specifier` | `public B` | |
| 56 `capture` | `&x`, `this`, `y = 1` | `initializer` |
| 57 `template_argument` | the `int` of `f<int>` | `operand` when it is an expression |
| 58 `attribute` | the `nodiscard` of `[[nodiscard]]` | `operand`, for `alignas`, `assume`, `enable_if`, `diagnose_if` |

**The values of `part`**: 0 `none`; one of a node at most: 1 `condition`,
2 `then_branch`, 3 `else_branch`, 4 `body`, 5 `init`, 6 `increment`,
7 `callee`, 8 `object`, 9 `left`, 10 `right`, 11 `operand`,
12 `initializer`, 13 `inner`, 14 `variable`; any number: 15 `arguments`,
16 `parameters`, 17 `statements`, 18 `members`, 19 `bases`,
20 `member_initializers`, 21 `enumerators`, 22 `captures`,
23 `template_arguments`, 24 `template_parameters`, 25 `declarators`,
26 `attributes`, 27 `handlers`.

**Both enumerations are open.** A later version adds values, gives a node
that was an `other_…` a value of its own, and adds nodes and parts. The
number of a value never changes. A transform handles a value it does not
know: a `switch` over either has a `default`, and a walk goes through
`children_of(n)`. Any `unsigned` value converts to either enumeration; for
one this version does not have, `nodes_of` and `children_of` answer an
empty list and `child_of` null. Each enumeration has one more enumerator,
reserved and the value of no node, so that a compiler with a warning for
an enumeration's unhandled values gives it for every `switch` without a
`default`. Kiln has no such warning today.

**Named gaps.** What the tree does not say yet, because the front end has
no record of it. Each has its program in
`crates/slip_script/tests/api/tree/gap-*`; the last column names the
transformations that need it.

| Gap | Program | Today | Needed by |
|---|---|---|---|
| 1 | `int h(const O &); h({o});` | the argument is the node `o`, without an extent (§6.7: it is not all of the argument); the braces are in no node | signature change, extract and inline |
| 2 | `O a{1};`, `O a(1);`, `: m(1)`, `new (O)(1)` | the `construction` has its arguments and no extent: the record starts at the declared name or the type | loop modernisation, extract and inline |
| 3 | `TB<1 + 2> v;`, `Nt<1 + 2>::f` | an argument list written in a type or a qualifier is no part of any node, nor are the expressions in it | signature change, code generation |
| 4 | `int a[g(1) + 1];`, `decltype(g(2)) d;`, `noexcept(g(3))` | the expression is not a node | signature change, extract and inline |
| 5 | `template <class T> static T f(T);` | no extent for the `inner` of a function, variable, alias or friend template: where the declaration starts after the head is not recorded | signature change, extract and inline, code generation |
| 6 | `[[likely]] i++;` | the attribute is a child of a statement whose extent does not hold it | none of the reference transformations |
| 7 | `template <class T> template <class U> void X<T>::m(U) {}` | the outer head's parameters are no nodes; a member that is no template has no `template_parameters` at all | signature change |

Also: the decl-specifiers a group of declarations shares belong to no node
(rule 6), and a node that holds a directive has no extent (rule 6). An
expression only the tree returns (one that is no call and no written
argument) may be refused by `expect_changed` with `unsupported` (§7.5
rule 2: the host cannot establish its unit); a statement and a clause
always are.

**Cost.** One host call per question, whatever the size of the unit, and
a second one for a list of more than 16 (§3.3); the tree is built at the first question of a run that needs
it, once (§7.6, `api.trees_built`).

## 7. Effects

An effect is a request. It is recorded in the run output (§7.6) and has no
other consequence in the run. What Slip does with a request is decided by
reduce, apply and verification.

### 7.1 Code values

```cpp
class code { public: constexpr code() noexcept; };      // the empty text

consteval code text(std::string_view);
consteval code identifier(std::string_view name);
consteval code spell(info entity);
consteval code copy(range);
consteval code copy(info reference_or_expression);
template <class... Pieces> consteval code cat(const Pieces&... pieces);
```

A `code` is a sequence of **pieces** held by the host. There are four
kinds of piece:

| Piece | Made by | Means |
|---|---|---|
| literal | `text(s)` | the bytes of `s` |
| identifier | `identifier(n)` | the identifier `n`, written as a name (rule 7) |
| copy | `copy(r)` | the text of `r` in the result of the Slip run: the bytes of `r` with every accepted edit that lies properly inside `r` applied |
| spelled entity | `spell(e)` | a name that denotes `e` at the place the code is put (§7.2) |

1. `text` accepts any bytes.
2. `copy(r)` throws `invalid_handle` for a null range. The copy of an
   empty range is the empty code, as `text("")` is: the bytes of an empty
   range are none, so it is no piece. `copy(x)` is
   `copy(extent_of(x))` and so throws `invalid_handle` when the extent is
   null.
3. **Copy is by reference, not by value.** Two transforms, or two parts of
   one, compose because of this: swapping two arguments does not undo a
   rename inside one of them. An edit lies **properly inside** `r` if its
   range is within `r` and is not the whole of `r`. An edit of exactly `r`
   says what goes where `r` was, and a copy of `r` says where the text of
   `r` goes; neither is applied to the other, which is what lets two
   ranges be exchanged. An accepted edit that shares a byte with `r` and
   is neither within it nor contains it conflicts with the copy. A version
   of Slip that cannot apply an edit properly inside a copied range must
   reject the edits involved as a conflict; it must never apply the stale
   bytes.

   (a) **Two different edits of one range conflict.** A second request
   that replaces exactly `r` with different pieces is a different edit
   of the same range; both are rejected. So in version 0 a wrap,
   `replace(extent_of(call), cat("g(", copy(call), ")"))`, cannot be
   combined with an exchange that moves the same call.

   (b) **Copies must be well-founded.** Say that an edit *draws on*
   another when the other lies properly inside a range the first copies.
   `replace(x, copy(r))` with `x` properly inside `r` draws on itself: it
   asks for the text of `r` with the edit at `x` applied, which contains
   the text of `r`. Among the accepted edits no edit may draw on itself,
   directly or through a chain of edits each drawing on the next. Edits
   on such a cycle are a conflict and are rejected. The host records the
   requests (§7.3 rule 3); it is reduce that rejects.

   (c) **A nested edit must be carried.** An accepted edit that lies
   properly inside the range of another accepted edit reaches the result
   only through a copy: the outer edit copies a range that the inner one
   lies properly inside (or copies a range whose edits do, and so on;
   the exact relation is `spec/edits.md` §5.5, "effective"). An inner
   edit that the outer edit does not carry would be accepted and change
   nothing, since its bytes are replaced by the edit around it. That is
   a disagreement between two requests, not an order of application:
   both edits are rejected (`buried`, `spec/edits.md` §5.5). So
   `replace(extent_of(call), text("g()"))` conflicts with a rename of an
   argument of that call, and `replace(extent_of(call), cat("g(",
   copy(argument), ")"))` does not.
4. `spell(e)` throws `wrong_kind` if `e` is not an entity, and
   `unsupported` if `e` is never spelled: a parameter (of a function or
   of a template), an entity with no identifier, an entity that no
   written name denotes by an identifier of its own (an implicit member,
   which has no written declaration and is made from no written entity;
   a using-declaration; a deduction guide; a structured binding).
   Likewise if the digest has no key for `e` (an entity declared in a
   function body): a spelling that could not be checked (§7.2 rule 5) is
   not given. Every other entity is spelled: the piece holds the entity,
   and its text is chosen where the code is put (§7.2). So is an entity
   that cannot be named by a qualified name without template arguments:
   a specialisation or a member of one, a member of a class template, an
   entity declared in an unnamed class (an unnamed enumeration is not a
   class: rule 2 of §7.2 skips it), an entity whose only declarations
   are friend declarations (qualified lookup does not find it,
   [namespace.memdef]/3). Its piece is its identifier where the place
   takes a sibling's identifier (§7.2 rule 1, at the extent or at a name
   range), and `replace` throws `unsupported` where the place takes the
   fully qualified spelling (§7.2 rule 2), whether the piece is the whole
   code or one of the pieces of a `cat`. That is the error `spell` gave
   for such an entity before (WP-137), so a transform that catches it
   reads one kind wherever it is thrown; its message names the entity,
   and the subject place of the refusal (§2.8 rule 3) is the range
   replaced. `cat` refuses nothing: it has no place.
5. `cat` concatenates. A piece is a `code`, a `range` (as by `copy`) or a
   value convertible to `std::string_view` (as by `text`). An `info` is
   not accepted: the caller says `spell` or `copy`.
6. Code values are immutable. Adjacent literal pieces are one piece; an
   empty literal is no piece. Two code values with the same pieces are
   interchangeable.
7. **An identifier piece.** `identifier(n)` takes `n` as a value, not as
   code: it must be one identifier as §6.1 rule 1 takes one (one
   component; `limit_exceeded` above §7.7's bytes in one identifier
   argument, then `invalid_argument`, or `unsupported` for `$` and
   non-ASCII code points). Its text is the bytes of `n`. It is never
   joined with a literal or another identifier beside it: the record
   says that a name was put there, and which (§7.6). `text(n)` writes the
   same bytes as a literal and stays the general form; a transform that
   writes a name writes it with `identifier`. What an identifier piece
   claims, and what verification checks of it, is §7.2 rule 6.

Why code values live in the host: a host call costs about as much as
eight evaluator steps, and building the same text with `std::string` in
the evaluator costs hundreds. More important, a string cannot say "copy"
or "this entity"; a code value can, and those two are what make edits
composable and checkable.

### 7.2 The spelling of an entity

A spelled-entity piece is turned into text by the host when the edit is
recorded. Version 0 has two spellings.

1. **Sibling.** If the edit is `replace(extent_of(R), c)`, `c` is exactly
   one spelled-entity piece for an entity `E`, and all of
   - `E` has an identifier,
   - `parent_of(E)` equals the parent of the origin of `referent_of(R)`,
   - lookup at `R` found the referent directly, not through a
     using-declaration,
   - `name_range_of(R)` is not null,

   hold, then the recorded edit replaces `name_range_of(R)` with the
   identifier of `E`. The qualifier that was written is left as written.
   If several references have that extent (§5.4 rule 3), the conditions
   must hold for each of them, and their name ranges must be one range.
   The references with one extent are taken, and given, in unit order.

   **At a name range.** If the edit is `replace(n, c)`, `c` holds a
   spelled-entity piece for `E`, and `n` is no reference's extent but is
   the name range of references or of declarations (`name_range_of`;
   `n::f` has the name range `f`), then `c` must be exactly that one
   piece and each of these must hold: `E` has an identifier; for each
   reference `R` named at `n`, the last three conditions above; for each
   declaration `D` named at `n`, `parent_of(E)` equals the parent of
   `D`'s entity. The recorded edit replaces `n` with the identifier of
   `E`, as above. When `n` names declarations only, the record is
   `identifier(` the identifier of `E` `)` with no key (rule 6), not a
   spelled piece: a declaration's own name is no written reference
   (`spec/verify.md` §10.7), so an obligation there could never be
   checked and would always be `unseen`; the digests judge what a
   declaration's name declares. The record there does not say which
   entity was meant. That changes when declarative references exist
   (WP-133, under the feature test
   `__slip_lib_meta_declarative_references`). Otherwise `replace` throws `invalid_argument`: a name
   range takes a sibling's identifier, and another entity is spelled at
   the extent, where its qualifier can be written. Rule 2 is never used
   at a name range (it would put `::n::g` after the qualifier written,
   `n::::n::g`).

   **An entity with no qualified name** (§7.1 rule 4) takes both forms
   as any other entity does, and the second condition compares the
   pattern's parent: `parent_of(E)` with the parent of the referent's
   origin (§5.5), never of the referent. So a member of a class template
   `W::g` is a sibling at a reference to `W<int>::f` and at one to
   `W<long>::f`, whose origin is `W::f`, and is no sibling at a reference
   to a member `W<char>::f` that an explicit specialisation declares,
   which is its own origin; the explicit specialisation's own `W<char>::g`
   is a sibling there. A member of an instantiation, `W<int>::g`, has the
   instantiation as its parent and is a sibling of no origin: at a name
   range `replace` throws `invalid_argument`, at an extent the place
   takes rule 2. **An entity that is not its own origin** (a
   specialisation, a member of an instantiated class) can never be
   spelled at a reference: the name written there is checked against the
   origin of what it denotes (rule 5), never against `E`, so the
   spelling could not hold: a name without template arguments can
   assert only an origin. Where the conditions above hold for a
   reference and `E` is not its own origin, `replace` throws
   `unsupported`, naming `E` and saying to spell the origin instead
   (reached by `lookup` in `parent_of(E)`, §6.1 rule 8). The origin's
   key is not recorded under a piece that holds `E`: that would give a
   spelling whose check is weaker than what the transform holds, and a
   spelling that could not be checked is not given (rule 5). (At a
   name range that names declarations only, the record is an identifier
   with no key, as above, and nothing is checked against `E`.)
2. **Fully qualified.** Otherwise the text is `::` followed by the
   identifiers of `E`'s enclosing scopes and of `E`, separated by `::`.
   Unnamed namespaces and unnamed enumerations are skipped; inline
   namespaces are named. An entity with no qualified name has no such
   text: `replace` refuses it (§7.1 rule 4).
3. The rule depends only on the subject unit at the place of the edit, so
   every subject unit that sees the same place records the same edit.
4. The API promises that the text is the host's best spelling of `E` and
   that the record says which entity was meant (§7.6). The host does not
   promise that the spelling resolves; rule 5 has it checked. Later
   versions may choose shorter spellings in more places. The text is not
   observable by the transform.
5. **Every spelling is checked.** For every accepted edit with a
   spelled-entity piece, verification checks, in the post-image, that
   the name written where the piece's text landed denotes the entity the
   piece records: in each observer that parses those bytes there is a
   reference whose name ends where the piece's text ends, and the origin
   (§5.5) of its referent has the recorded `KeyId` under the rules of
   the Slip run (§7.5). A name there that denotes anything else is a
   verification failure of that observer, whether or not the unit that
   holds the name is declared changed. A spelled piece that no observer
   could check is a failure of the Slip run's verification (`unseen`,
   `spec/verify.md` §10.3): the text landed in a skipped conditional
   group, in an unused macro argument, or in a name that is resolved
   only at instantiation, and so was written on the transform's word
   alone. That is the conservative reading and it is the rule; what
   would let such a piece be counted residue instead is an open question
   of `spec/verify.md`. The check is made by the trusted base from the
   record; nothing the transform does after `spell` affects it. The
   normative text of the check is `spec/verify.md` §10; this rule states
   what a transform's author may rely on.
6. **What an identifier piece claims.** An identifier piece (§7.1 rule
   7) claims nothing about what the name it writes denotes, with one
   exception. When it is the whole replacement of the name range of a
   reference (`replace(name_range_of(R), identifier(n))`, or the name
   range of several references, §5.4 rule 3) and the origin of the
   referent of that reference is declared renamed to exactly `n`
   (§7.5 rule 3) by this run, the host records the piece with that
   origin's `KeyId`, in the same terms as a spelled piece's key, and it
   is checked as a spelling is: rule 5, also in a unit declared changed.
   That is how a rename written with `identifier` keeps every reference
   it rewrites checked. The host decides this when the run ends, from
   every `expect_renamed` the run made, so the order of `replace` and
   `expect_renamed` does not matter. There is no key when the referent's
   origin is not declared renamed, or is declared renamed to another
   identifier, when the range names no reference (a declaration's name
   only, or no name range at all), when the piece is not the whole
   replacement, and when the references named at the range have origins
   that do not all have the one key (two references at one name range
   that disagree). The key is decided by the references named at the
   range alone. A declaration's name is no reference and has no
   obligation (`spec/verify.md` §10.7); when one range is the name of
   references and of declarations too (a macro argument written once and
   expanded into both), the key and its obligation are the references',
   and the declaration there is judged by the digests like any other. A
   transform that means an entity says `spell`: `identifier` is for a
   name whose meaning the transform does not assert.

### 7.3 `replace` and groups

```cpp
struct edit_options {
  group atomic = {};
  std::string_view note = {};
};
consteval group new_group();
consteval void replace(range, code, edit_options = {});
```

1. `replace(r, c, o)` requests that the bytes of `r` be replaced by the
   text of `c`. `c` may be empty: that requests deletion.
2. It throws `invalid_handle` for a null range, `invalid_argument` for an
   empty range (insertion is not in version 0), `not_editable` when
   `is_editable(r)` is false, and `invalid_handle` when `r` is not a
   range that `name_range_of` or `extent_of` returns in the subject unit
   (§5.2 rule 2): only such a range has a known tier (§5.4).
3. The host does not check that requests are compatible with each other.
   Two requests of one run for overlapping ranges are both recorded.
4. `new_group()` returns a group with no member. `o.atomic`, if not the
   default, makes the edit a member of that group. Slip applies all
   members of a group or none. A group is local to its run: no
   operation of version 0 makes edits from different subject units
   atomic. The person running Slip can: a request that is `indivisible`
   (`spec/edits.md` §3; `slip map --transform … --indivisible`) makes
   every edit of the Slip run one group, applied everywhere or nowhere.
   A run cannot ask for it and cannot observe it.
5. `o.note` is shown beside the edit in reports. It does not affect
   whether two requests are the same edit. An empty note is no note.
6. `edit_options` gains members over time. A transform must initialise it
   with designated initialisers; other forms are outside the stability
   promise.
7. **A run is silent about what it does not request.** A subject unit
   that reads a range another subject unit edits, and requested no edit
   there, says nothing: version 0 has no operation that says "these
   bytes must stay" (`keep`), "these bytes would have to change and
   cannot" (`refuse`) or "this subject unit cannot tell" (`unresolved`).
   Those stances, and the subjects and links that tie entities together
   across subject units, are claimed by native transforms only
   (`spec/edits.md` §4.2, §4.8). Reduce therefore accepts an edit that
   one subject unit requested and others were silent about, and a
   disagreement between them is found by verification, later and less
   precisely than reduce would find it. What the API would have to
   offer for a transform to say more is listed in `spec/edits.md`
   "Open questions"; version 0 offers none of it.

### 7.4 Reports

```cpp
enum class severity : unsigned { note = 0, review = 1, error = 2 };
consteval void report(severity, std::string_view message);
consteval void report(info where, severity, std::string_view message);
consteval void report(range where, severity, std::string_view message);
```

1. A report is a message for the person running Slip, attached to a place
   in the subject, or to the subject unit when no place is given.
2. `note` is information. `review` marks a place a person should look at;
   the Slip run is still usable. `error` says the transform could not do
   its job in this subject unit: Slip must not apply the edits of a Slip
   run that has an `error` report unless told to (`--allow-errors`,
   §2.8 rule 4).
3. The place of an `info` is: for a reference, an expression, a
   statement or a clause, its extent; for a declaration, its name; for an entity, the name of its
   first written declaration. If that is not a range of tier 0 or 1
   (a call that is all of a replacement list, `CALL` with `#define CALL
   f(2)`), the report is attached to the nearest place the host can
   name (the macro
   invocation that produced it) and says so; if the host can name none,
   the report has no place and says that its value's place could not be
   named. An entity with no written declaration has no
   place.
4. `severity` is open. A value the host does not know throws
   `invalid_argument`.

### 7.5 Declared changes

A transform cannot switch verification off, weaken it, or tell it what to
conclude. It can declare that a specific change is intended; the
declaration is recorded, reported, and checked as far as it can be.

```cpp
consteval void expect_changed(info reference_or_expression, std::string_view why);
consteval void expect_renamed(info entity, std::string_view new_identifier);
```

1. `expect_changed(x, why)` declares that the meaning of the digest unit
   that holds `x` is intended to change. `x` is a reference or an
   expression whose extent is not null: a declaration is made at a place
   (rule 7). The unit is the innermost entity that `spec/digest.md` §2.1
   makes a unit and whose declaration contains `x`. The host records the
   key of that unit, the keys of the units of this subject unit that
   `spec/digest.md` §2.2 derives from it (its resolved properties, its
   instantiations, implicit or explicit, of it and of its members), and
   with each the extent of `x`. Which declaration contains `x`:
   - A declaration at block scope is contained by the function whose
     body holds it, whatever its kind (a local class and its members, a
     local alias, a block-scope function declaration and its parameters,
     default arguments and exception specification). A block-scope
     `extern` declaration (a function, a variable) also declares an
     entity of the namespace, whose unit holds the declaration's type:
     a name in it is contained by both, but for a name in a parameter's
     default argument, which only the body has.
   - A name or an expression in the decl-specifiers shared by a
     declarator group (`S a, b;`, `X<g(1)> a, b;`, `typedef X<1> T1,
     T2;`, `alignas(g(8)) int a1, a2;`) is contained by every
     declarator of the group; at block scope they are all in the one
     function's unit.
   - A name in a class's head (a base specifier, the arguments of a
     specialisation) is contained by the class; for a class template,
     the derived units are those of every instantiation and of its
     members.
   - An expression and its callee's reference are answered each on its
     own: an expression of a header entered in two units has its own
     unit, while the one written name has two.
2. It throws `unsupported` when `x` is an entity or a declaration, when
   the extent of `x` is null, and when the unit is keyed by content
   (`spec/digest.md` §3.3) or has no key the digest can compute. It
   also throws `unsupported` when the host cannot establish which unit
   holds `x`, or when `x` is contained by declarations of two units: a
   name or an expression in the decl-specifiers shared by two
   declarators outside a body, a name in a block-scope `extern`
   declaration's type, a name in a friend declaration's decl-specifiers
   (the friend and what it declares are two declarations of one
   extent), a name written once in a file entered in two units, a name
   whose holder the front end does not record. The host never guesses a
   unit.
3. `expect_renamed(e, n)` declares that entity `e` is intended to be
   declared with identifier `n` and to be otherwise unchanged, in the same
   scope. The host records the rule of `spec/verify.md` §2.1 that undoes
   it. It throws `wrong_kind` if `e` is not an entity, `invalid_argument`
   if `n` is not an identifier, is `e`'s identifier, or if this run
   already declared a different name for `e`, and `unsupported` if `e` is
   not a unit keyed by name. Two entities declared renamed to one name in
   one scope are both recorded: verification is what refuses that. An
   identifier piece `identifier(n)` that is the whole replacement of the
   name range of a reference whose referent's origin is `e` takes `e`'s
   key and is checked as a spelling (§7.2 rule 6), whatever declarations
   are named at that range too.
4. Both are idempotent: declaring the same thing twice is declaring it
   once.
5. **What a declaration does.** `expect_changed` becomes an entry of
   `changed` in `spec/verify.md` §2: verification does not compare that
   unit, requires that it still exists, and compares every other unit.
   `expect_renamed` becomes a rule: verification compares everything,
   under the renaming.
6. **What keeps a declaration honest.** Every declared unit is listed in
   the report of the Slip run with its reason, and the summary states how
   many units were exempt out of how many compared. A declaration that no
   subject unit needed is reported (`spec/verify.md` §2.2). A wrong rule
   cannot make two different programs compare equal (`spec/verify.md`
   §2.1).
7. **A declaration holds only with an edit at its place.** The place of
   a declaration is the extent of `x`. Slip puts the declaration in force
   only if it accepts an edit of this Slip run that shares a byte with
   that extent; a declaration whose edits were all rejected exempts
   nothing. Version 0 has no declaration without a place: that is why
   rule 2 refuses an entity, a declaration and a null extent.
8. Version 0 cannot declare that an entity is created, removed, or moved
   to another scope.

### 7.6 The run output

This is what a run hands to the rest of Slip: the output of a completed
run, or the record of a failed one (§2.8). This section fixes the
content. The encoding in a shard is `spec/edits.md` §4, by the mapping
of its §4.8: an `Edit` is a `replace` claim there, and nothing of a run
output is lost.

```
RunResult := completed(RunOutput) | failed(RunFailure)

RunFailure :=
  transform:  TransformId
  kind:       uncaught | not-constant | step-budget | memory-budget | depth-limit | host-failure    (§2.8)
  message:    text                the diagnostic's first line
  place:      none | (file of the transform unit, line, column)     where in the transform it arose
  rendered:   text                the diagnostics as Kiln renders them, the call stack included
  refusal:    none | (function, errc, message, subject place: none | (file, lo, hi))
                                  for `uncaught` with a `slip::error` (§2.8 rule 3)
  counters:   list<Counter>       `api.host_calls`, `api.steps`, `api.peak_bytes` up to the failure

RunOutput :=
  transform:  TransformId
  edits:      list<Edit>          sorted by (file, lo, hi, pieces); no two equal
  groups:     list<list<index>>   each a sorted list of two or more edit indices; sorted; no two equal
  reports:    list<Report>        sorted by (file, lo, hi, severity, message); no two equal
  changed:    list<Changed>       sorted by (key, place, reason); no two equal
  renamed:    list<Rule>          spec/verify.md §2.1; sorted as a rule table
  counters:   list<Counter>

Edit :=
  file:    the file's identity (spec/model.md §6): path and content digest
  lo, hi:  byte offsets, lo < hi
  pieces:  list<Piece>
  tiers:   set of 0, 1; not empty §5.4: the tiers at which the requests that are this edit were made
  notes:   list<text>             sorted, distinct

Piece :=
    literal(bytes)
  | copy(file, lo, hi)
  | spelled(key: KeyId, text: bytes)      the entity meant, and the text chosen (§7.2)
  | identifier(bytes, key: none | KeyId)  a name written by `identifier` (§7.1 rule 7); its key: §7.2 rule 6

Report := place: none | (file, lo, hi);  severity;  message;  attached: bool   (§7.4 rule 3)

Changed := key: KeyId;  place: (file, lo, hi);  reason: text                    (§7.5 rules 1 and 7)
```

1. **Identity is content.** Two requests with the same file, range and
   pieces are one edit, within a run and across subject units. A group's
   identity is the set of its members. The output is a function of the
   set of requests that succeeded, not of their order or of a number the
   host assigned during the run; which requests succeed may depend on
   their order only through §7.5 rule 3 and §7.7. `tiers` and `notes`
   are no part of an edit's identity: requests that are one edit join
   them by union. One range can be reached at both tiers in one run (a
   header included twice, with a name that is a macro in one inclusion
   and a function in the other), so `tiers` is a set and not a number.
2. An edit is in at most one group: groups of one run that share a member
   are one group (all or none is transitive). A group with one member is
   not a group and is dropped; the edit stays. Across subject units
   reduce does the same: two subject units that see one edit in
   different groups (a header call whose second argument is edited only
   where a macro is defined) have made one larger group
   (`spec/edits.md` §5.5).
3. `KeyId` values are in the key space of the pre-image
   (`spec/verify.md` §2).
4. **Where a spelled piece lands** (for §7.2 rule 5) is not recorded by
   the run and need not be: the piece's offset inside the replacement is
   the sum of the lengths of the pieces before it, and the length of a
   copy piece is known only once the edits inside the copied range are
   decided. Whoever composes the copies (apply) therefore derives, for
   each spelled piece of each accepted edit, its byte range in the
   post-image, and hands it with the piece's `KeyId` to verification
   (and the same for each identifier piece that has a key, §7.2 rule 6):
   these are the obligations of `spec/verify.md` §10.1, which travel in
   the overlay (`spec/edits.md` §7.1). The encoding of `spec/edits.md`
   §4 keeps the pieces as pieces. An encoding that flattened them to
   text before reduce would have to record, for each spelled piece, its
   offset and length in that text and its `KeyId`, and the offsets
   would be valid only while no edit lands inside a copied range.
5. A failed run hands over nothing else: no edit, report or declaration
   it requested (§2.8 rule 1).
6. Counters (`spec/model.md`'s `Counter`): `api.host_calls`,
   `api.steps`, `api.peak_bytes`, `api.edits`, `api.reports`,
   `api.unresolved_spelling_matches` (§6.5 rule 6),
   `api.one_shot_key_servers` when it is not 0 (key questions of §7.5 a
   subject answered outside the run's own key server, each at the cost
   of the unit's keys computed again), `api.trees_built` when it is not 0
   (1: the run asked for the written tree, §6.9), and one
   `api.op.<name>` per operation that succeeded at least once, counting
   its calls that succeeded. `api.host_calls` counts every call, failed
   ones too: it is the evaluator's number, as `api.steps` and
   `api.peak_bytes` are, and the three are added by whoever runs the
   evaluation, not by the host that answers the operations.

### 7.7 Limits of a run

| Limit | Value |
|---|---|
| code values | 2^22 |
| bytes of text in pieces, in total: literal bytes and the text of spelled and identifier pieces | 2^28 |
| pieces, in total | 2^22 |
| pieces in one code value | 2^16 |
| edits requested | 2^20 |
| groups | 2^20 |
| reports | 2^16 |
| declared changes, distinct (`changed` of §7.6) | 2^20 |
| bytes in one note, reason or message | 2^12 |
| bytes of text arguments held, in total: notes, messages, reasons and new identifiers | 2^26 |
| bytes in one qualified name or identifier argument | 2^12 |
| integers in one answer; bytes in one answer (§3.3) | 2^28 - 1 each |
| failures whose text is kept (§3.5 rule 3) | the first 2^16, and the most recent |

Exceeding one throws `limit_exceeded`, except the last row, which fails
nothing (§3.5 rule 3); holding exactly a limit does not exceed it. The
totals count what the run holds: a piece, its text, a note or a reason
counts once in every code value, recorded edit or declared change that
holds it, so `cat` and `replace` count again what they copy. Pieces held
by intermediate code values count in the same total as pieces in edits
and are not released during a run, so "pieces, in total" binds before
"code values": `replace(x, cat("g(", copy(y), ")"))` costs about 9
pieces per edit. A place holds its file's identity, which the run holds
once per file whatever number of places name it; paths are not counted.
The limits
are part of the API level and are the same on every machine.

## 8. Stability

### 8.1 The versioned namespace

```cpp
namespace slip { inline namespace v0 { /* every name of this specification */ } }
```

1. A transform writes `slip::lookup`. The inline namespace is the major
   version of the API.
2. While this specification is `draft`, `v0` may change between Slip
   releases; every change raises a feature-test value.
3. When this specification becomes `stable`, the following hold for `v0`
   for as long as a Slip release ships it:
   - no name is removed and no declared signature changes in a way that
     makes a conforming call ill-formed or changes its meaning;
   - a function's documented results do not change, except that sequences
     whose coverage is stated to grow (§6.5 rule 5, §6.7 rule 2) grow,
     and that `unsupported` may become an answer;
   - enumerations marked open gain values; structures marked extensible
     gain members; no other type changes.
4. A change that cannot keep those promises is made in a new inline
   namespace (`v1`). A Slip that makes `v1` inline still ships `v0` as a
   non-inline namespace, and a transform selects it with
   `namespace slip { using namespace v0; }` or by qualifying. `v0` is
   withdrawn only by a release that says so, after one that warned.

### 8.2 Feature tests

| Macro | Value | Covers |
|---|---|---|
| `__slip_lib_meta` | `202611L` | §4, §5, §6.1 to §6.6; also the API level |
| `__slip_lib_meta_calls` | `202611L` | §6.7 |
| `__slip_lib_meta_code` | `202611L` | §7.1, §7.2 |
| `__slip_lib_meta_edits` | `202611L` | §7.3 to §7.5 |
| `__slip_lib_meta_scope_lookup` | `202611L` | §6.1 rule 8 |
| `__slip_lib_meta_identifier` | `202611L` | §7.1 rule 7 |
| `__slip_lib_meta_tree` | `202611L` | §6.9 |

1. A macro is defined by `<slip/meta.h>` exactly when the feature is
   present. Its value is the year and month in which the feature's
   specification last changed, and never decreases.
2. A feature added later gets its own macro. The three named in §6.5
   rule 4 are reserved for the coverage they announce.
3. A transform states what it needs with `#if` and `#error`. There is no
   host function that reports features (§2.6 rule 4).

### 8.3 Adding and retiring

1. **Adding a function** adds a declaration to the header, an operation to
   §3.2 if it needs one, a section here, a conformance test, and a
   feature-test macro or a raised value.
2. **Retiring a function** within a major version is not possible. It is
   marked deprecated in the header (`[[deprecated]]`), keeps working, and
   is absent from the next major version.
3. **Retiring an operation** removes it from the header; the host stops
   serving it when it no longer serves any header that uses it (§3.6).

### 8.4 Provisional names

A provisional name is specified and tested like any other, and is exempt
from §8.1 rule 3: it may be renamed or change shape when the paper it
borrows from settles or when use shows the shape is wrong. Each has a
feature-test macro of its own or is listed here.

| Name | Why provisional |
|---|---|
| `calls_to`, `callee_of`, `callee_reference_of`, `arguments_as_written`, `is_call` | the split between a call as written and as resolved is expected to gain an "operands" view, and member calls an object view |
| `text`, `spell`, `copy`, `cat`, `class code` | expected to be joined, and perhaps renamed, by a token-sequence literal once the C++ code-generation proposals settle |
| `parameters_of` applied to an entity | which declaration's parameters an entity has is unsettled in the reflection papers too |
| `extent_of`, `name_range_of`, `source_text_of` | the names may follow whatever the standard adopts for source ranges |
| `declarations_of` | no counterpart in standard reflection yet |
| `extent_of` of a declaration that shares its specifiers with others (§6.9 rule 6) | it changes when types and declarators become nodes |
| `template_declaration`, `inner`, and which declarations have `template_parameters` (§6.9 rule 8) | the front end does not record every template head yet (§6.9, gaps 5 and 7) |

Everything else in this specification is intended to be carried into the
stable `v0` unchanged.

## 9. Granularities and cost

The design names three granularities: A, a built-in transformation driven
by data; B, native selection with C++ actions; C, C++ throughout.

1. **A is not in this API.** A native rename is a command of Slip
   (`slip rename`, `spec/edits.md` §9), not a function a transform
   calls. It and a transform write the same claims (`spec/edits.md` §4)
   and go through the same reduce, apply and verification; one Slip run
   has one request (§2.2), so the claims of the two are not combined in
   one run.
2. **B, in version 0, is the selectors.** `calls_to` and `references_to`
   are evaluated natively over indexes the host builds; the transform
   loops over the result in the same run. There is no callback
   registration and no isolation between sites.
3. **C is everything else** in §6.

Cost model, from Kiln's measurements (`kiln-landed-2026-11.md` §4.4):

| Quantity | Cost |
|---|---|
| a run that does nothing | about 75 ns |
| a host call | about 90 ns plus the host's own work, and one step per integer or byte passed |
| compiling the transform unit, once per worker process | 50 ms to 1.2 s, by how much of the standard library it includes |
| `swap_arguments.cpp` (§10.1), per call site | 15 host calls and a few hundred steps: about 2 µs |
| the same, per subject unit with no site | one run and two `lookup`s: under 1 µs when the name is absent |
| the host's indexes | built on first use in a run: one pass over the reference table for `references_to`, one walk of the written bodies for `calls_to`, one walk of the written declarations for the tree of §6.9 |

4. **What is memoised.** Nothing, by Slip, in version 0. The host builds
   each index at most once per run. Kiln never caches a call that reached
   the host.
5. The cost of a Slip run with a transform is therefore the cost of
   parsing the subject, plus the indexes a transform asks for. The
   harness records both (`spec/harness.md` §7).

## 10. Examples

The two files are complete programs and are part of the conformance suite
(`## Tests`). They use nothing outside this specification.

### 10.1 Replace `lib::foo(a, b)` with `lib::bar(b, a)`

`resource/examples/swap_arguments.cpp`. For each pair of its table (the
macro `SWAP_PAIRS`, given with `-D`), every call of the first function with two written arguments has its
callee respelled as the second function and its arguments exchanged, as
one atomic group, and the enclosing declaration is declared changed. Every
call it cannot rewrite and every use of the function that is not a call is
reported for review.

### 10.2 Rename a free function

`resource/examples/rename_function.cpp`. Every function named
`RENAME_FROM` at namespace scope is declared renamed to `RENAME_TO`, and
the name is replaced at every declaration and every reference. A place
that cannot be edited is an `error` report, because a rename that misses a
place does not compile.
The new name is written as an identifier piece (§7.1 rule 7), and a
function already declared with it in the same scope is found by
`lookup(parent_of(f), RENAME_TO)` (§6.1 rule 8): the example takes no
string apart and builds none. At each reference the piece takes the
function's key, since the function is declared renamed to that identifier
(§7.2 rule 6), and so every reference rewritten is checked; at the
declarations it has none, and the digests judge them.

## 11. The script test format

A script test checks the host against this specification with one subject
unit and one transform. It is a directory:

| File | Content |
|---|---|
| `transform.cpp` | the transform |
| `t.cpp` | the subject's main file |
| any other file | a file of the subject, visible to `#include "..."` |
| `expect.txt` | the expected result |

1. Both units are parsed from memory, as `spec/harness.md` §6.1 describes
   for `slip_kiln::snippet`. The subject's header lines (`// std:`,
   `// target:`, `// args:`) are those of §6.1 there.
2. `transform.cpp` may begin with header lines of the same form:

   | Line | Meaning |
   |---|---|
   | `// spec: §N.M` | required: the section the test covers |
   | `// args: ...` | author's options (§2.1 rule 2) |
   | `// steps: N`, `// bytes: N`, `// depth: N` | budgets (§2.5) |
   | `// owned: no` | no file of the subject is editable (`no` is the only value) |
   | `// xfail: reason` | as `spec/harness.md` §6 |
   | `// counters: a, b` | the counters rendered (rule 3) |

3. `expect.txt` is the rendering of the result: for a completed run, the
   run output of §7.6, one item per line, places as
   `file:line:col-line:col` (the end exclusive, columns in bytes), keys
   as the names `spec/verify.md` §6 gives them, counters omitted except
   those the test lists with `// counters: a, b`; for a failed
   run, the failure kind and the diagnostic's first line; for a transform
   that does not compile, the error name. The exact grammar is fixed by
   the work package that builds it and recorded under `spec/landed/api/`
   (`WP-090.md`). The rendering is compared with `expect.txt` byte for
   byte: no normalisation of line ends, trailing blanks or a final
   newline.
4. A transform test of `spec/harness.md` §6, which runs the whole
   pipeline, names a programmable transform as a `.cpp` file with the same
   header lines.
5. A test whose subject has errors, or whose transform reads a file of the
   test's directory, is an error of the test. A `host-failure` is never a
   rendering: it fails the test whatever `xfail` says.
6. The subject is every file of the directory at any depth, except
   `transform.cpp` and `expect.txt` at its top.
7. `SLIP_BLESS=1` writes `expect.txt` from the rendering; `1` is its only
   value, and a test that says `// xfail:` is not blessed (its
   `expect.txt` is written by hand). A blessed file is reviewed like
   code. `cargo xtask ci` refuses to run while `SLIP_BLESS` is set.

## 12. Errors

Errors of the tool, as opposed to `slip::error` in a transform (§4).

| Error | Raised when | Section |
|---|---|---|
| `transform-option` | an option the transform command line may not have; a value, transform file or resource directory that begins with `@` or holds a NUL byte; a path that is not absolute; a `-D` whose replacement holds `embed` | §2.1 rules 2 and 6 |
| `transform-compile` | the transform unit has an error; it may use `#embed` or `__has_embed`; Kiln stopped before compiling it (a transform file that cannot be read) | §2.1 rules 5 and 6 |
| `transform-header` | the unit did not read this build's `<slip/meta.h>` | §2.2 |
| `host-failure` | not the transform's fault: Kiln panicked compiling it; Kiln's stack guard tripped compiling it (the host's limit); the host gave the compiling thread less than the stack of §2.5 rule 5 | §2.5 rule 5 |
| `entry-missing`, `entry-overloaded`, `entry-not-function`, `entry-not-consteval`, `entry-parameters`, `entry-type`, `entry-undefined` | the condition in the table of §2.3 rule 2 | §2.3 |
| `entry-reserved` | a function with a reserved entry name | §2.3 |

Failures of a run are in §2.8.

## 13. The design document

`docs/design/01-transform-api.md` was aligned with this specification on
2026-11-22: it uses the names and forms of version 0 and marks what it
describes beyond version 0 as later.

## 14. Not in version 0

Reserved for later versions; none of these names may be used for anything
else: `insert`, `remove`, `create_file`, `before`, `after`, `relocate`,
`contribute`, `holds`, `guard`, `fact`, `on`, `file`, `file_of`,
`path_of`, `type_of`, `operands_of`, `object_of`, `origin_of`,
`template_of`, `enclosing_declaration_of`, `statements_of`,
`constant_value_of`, `expansions_of`, `tokens_of`.

## Tests

To be created by the work packages named; none exists yet.

| Path | Covers | Work package |
|---|---|---|
| `crates/slip_kiln/tests/session.rs` | §2.1, §2.2, §2.5: compile once and run many; the files read; each failure of a run as Kiln reports it; a session and a subject alive at once | WP-080 |
| `crates/slip_script/tests/wire.rs` | §3: every operation's shape, both result conventions, count then fill, statuses 254 and 255, validation of forged handles and ranges; §7.6 canonical form | WP-081 |
| `crates/slip_script/tests/header.rs` | the two headers compile in the transform universe; every name of §4 to §7 is declared with the signature given; the feature-test macros; the header compiles with a second compiler when one is installed; `transform-header` | WP-082 |
| `crates/slip_script/tests/subject_entities.rs` | §5.5, §6.1 to §6.4 against Kiln, rule by rule | WP-083 |
| `crates/slip_kiln/tests/ranges.rs` | §1 unit order; §5.4 tiers 0 and 1 and each case that is neither | WP-084 |
| `crates/slip_script/tests/subject_references.rs` | §6.5, §6.6: one test per role; one per row of §6.5 rule 4 showing absence and the counter; a leading `::`; editability | WP-085 |
| `crates/slip_script/tests/subject_calls.rs` | §6.7 rule by rule | WP-086 |
| `crates/slip_script/tests/subject_tree.rs` and `tests/tree/` | §6.9 against Kiln: what is true of every tree, and the tree of each program | WP-595 |
| `crates/slip_script/tests/api/tree/` | §6.9 from C++, through the header: the rules, one test per row of rule 8's table, one per named gap | WP-595 |
| `crates/slip_digest/tests/api_keys.rs` | §7.5 rules 1 to 3: the unit that holds a place, its derived units, the rule of a rename, each refusal | WP-087 |
| `crates/slip_script/tests/effects.rs` | §7.1 to §7.7 against the fake subject: each piece kind, the sibling rule's conditions one at a time, each throw, identity by content, groups, reports, declared changes, limits | WP-088 |
| `crates/slip_script/tests/entry.rs` | §2.1 to §2.3: each error of §12 | WP-089 |
| `crates/slip_script/tests/contexts.rs` | §2.6: each forbidden context, in a plain function and in a template; the failure repeats in every run | WP-089 |
| `crates/slip_script/tests/budgets.rs` | §2.5, §2.8: each failure kind; a failed run has no effects | WP-089 |
| `crates/slip_script/tests/api.rs` and `tests/api/format/` | §11: the script test format and its runner | WP-090 |
| `crates/slip_script/tests/api/values/`, `lookup/`, `structure/`, `references/`, `ranges/`, `calls/`, `code/`, `effects/`, `errors/` | §4 to §7 from C++, through the header: one directory per section, at least one test per numbered rule | WP-091 |
| `crates/slip_script/tests/api/examples/` | §10: both examples on subjects that exercise every branch | WP-091 |
| `crates/slip_script/tests/isolation.rs` | §2.4 rule 3, §2.7: N runs in any order give the same outputs and step counts; a failed run leaves the next unaffected | WP-091 |
| `crates/slip_script/tests/api/lookup/r8-*`, `code/s7.1-r7-*`, `code/s7.2-r1-at-a-*`, `code/s7.2-r1-name-range-not-a-sibling`, `effects/s7.5-r3-identifier-and-expect-renamed`; `tests/examples.rs` | §6.1 rule 8, §7.1 rule 7, §7.2 rule 1 at a name range, §7.5 rule 3; no example writes text | WP-132 |
| `crates/slip_script/tests/subject_keys.rs` | §7.5 rules 1 to 3 over Kiln: the keys declared are the keys the digest gives | WP-095 |
| `crates/slip_digest/tests/spelling.rs` | §7.2 rule 5: a spelled piece that denotes the recorded entity; one that denotes another; one nobody parses; inside an exempt unit; under a rename rule | WP-096 |
| `crates/slip_cli/tests/transform_map.rs` | a transform run through a worker: the run output arrives in the shard; a failing transform fails the observer; one compile per worker | WP-092 |
| `crates/slip_script/tests/cost.rs` | §9: the cost table, measured (not in the gate) | WP-093 |
| `crates/slip_cli/tests/demo3_small.rs` | §10 end to end on a small corpus: plan, map, reduce, apply, verify | WP-094 |

## Open questions

1. **The standard library of the transform universe.** Version 0 uses the
   library Kiln finds on the machine and makes it part of `TransformId`.
   Shipping a pinned library with Slip would make a transform's behaviour
   the same on every machine; it is a packaging and licensing decision.
2. **Units derived from a declared unit.** §7.5 rule 1 has the host list
   the derived units it can see. An edit can also create or remove derived
   units (a call respelled to a function template instantiates a new
   specialisation). Decided for version 0: such a unit is **not exempt**,
   even when it is reachable only from exempt units; verification reports
   it as it finds it, and a transform cannot declare it. Open: whether a
   later version lets a transform declare created and removed units, or
   has verification derive the exemption.
3. **Stringised arguments.** A tier 1 edit inside an argument that the
   macro also stringises (`assert`) changes a string literal in a unit the
   transform did not declare. Verification reports it. Whether a rename
   should declare such units, and how the host would know, waits for the
   preprocessing record.
4. **A second entry per unit, chosen on the command line**, would let one
   file hold several transforms. Kiln's sessions support it; not needed
   yet.
5. **Identifiers outside the basic character set** in `lookup` and
   `expect_renamed`: the rule "as the source encodes them" is untested.
6. **A declaration with no place.** Version 0 refuses `expect_changed`
   for an entity or a declaration (§7.5 rule 2), because nothing could
   tie such a declaration to an accepted edit. It is lifted when
   declarations have ranges (request KR3): the place is then the
   declaration's extent.
