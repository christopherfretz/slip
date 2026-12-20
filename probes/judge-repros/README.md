# Two Slip verify refusals reduced to small programs (2026-12-20)

An LLVM 19.1.7-wide rename (`llvm::PowerOf2Ceil -> powerOf2Ceil`, 4,059
commands) left 193 commands not accepted, every finding with equal evidence
before and after. Two causes:

- Group 1, `unsupported kiln/spec-row-miss` (137 commands)
- Group 2, `unaccounted ParamData/flags-default-arg-pending` (56 commands)

All programs here compile cleanly with `clang++-19 -std=c++17 -fsyntax-only`
(except `default_arg_pending_failed_default.cpp`, whose error is the point).

## Binaries and what could not be shown

- **slip at revision 6785c90eb with Kiln 147b63a1d** (the run's revision) and
  **slip at revision 801164940 with Kiln a956d292a** (the current Kiln pin).
  Every result below is the same on both.
- **No `kiln++` was available**: no Kiln driver binary was built at either
  revision, and no build was allowed for this work. So the Kiln dump lines
  (`spec-miss L:C spec=... frame=...`, and the parameter's
  `default_arg`/flag pair) were **not** observed; the facts below come from
  Slip's verdicts (which map 1:1 to the Kiln records named) plus Kiln's code.
  The Kiln commands to print them are given per group.

## How to reproduce with slip

Each program is a one-file fixture. In a directory holding `X.cpp`:

```
compile_commands.json:
[{"directory":"<dir>","file":"<dir>/X.cpp",
  "arguments":["clang++","-std=c++17","-c","X.cpp","-o","x.o"]}]

slip rename --from helper --to helper2 --db compile_commands.json \
  --owned <dir> --store <dir>/store --report report.json -j 1
```

The rename of the unrelated `helper` only makes Slip verify the file; the
finding is in the before image and equal after. In `report.json`, read
`not_verified[0].not_waived` and `findings.groups[].cause` / `where`.

## Group 1: spec-row miss under a non-discarded frame

### Kiln fact

`WrittenRefs::spec_misses()` (Kiln `spec/ast.md` §18.9.4 "Misses"), type
`SpecMiss { spec, at, frame }` in `kiln_ast/src/written_refs.rs`:

```
/// The substitution frame class that produced a [`SpecMiss`]
/// (spec/ast.md §18.9.4 "Misses", WP-4788).
/// Ordered from strongest to weakest severity (`Instantiation < Unknown <
/// KeylessFrame < CommittedRepeat < DiscardedNoKey`): when two misses share
/// `(spec, at)`, [`WrittenRefs::note_spec_miss`] merges them and keeps the
/// minimum (strongest) frame class ...
pub enum SpecMissFrame {
    /// A real instantiation of a specialization (or a live non-repeat keyed
    /// substitution that lost a pattern node).
    Instantiation = 0,
    /// Only where the recording site truly cannot determine its frame class
    /// (fail-closed).
    Unknown = 1,
    /// A live frame that records no substitution key at all (e.g., implicit
    /// deduction guide synthesis or a keyless non-instantiation frame).
    KeylessFrame = 2,
    /// A repeat of an already-committed substitution key (WP-4665).
    CommittedRepeat = 3,
    /// A discarded or failed substitution attempt that had no covering key.
    DiscardedNoKey = 4,
}
```

Slip waives a miss only when every frame of the misses a unit owes is
`DiscardedNoKey`; any other frame gives `unsupported kiln/spec-row-miss`.
So each program below has at least one miss whose frame is `instantiation`,
`unknown`, `keyless-frame` or `committed-repeat`.

### The construct

A **member function template called with explicit template arguments through
an overloaded `operator->`, inside a template**, where the arguments are
dependent. The miss's `spec` is the enclosing specialization (the function
template instantiation whose body holds the call).

`spec_row_miss.cpp` (ProgramState.h family: `state->get<T>(sym)`,
`state->set<T>(sym, true)`, where `ProgramStateRef` is a smart pointer):

```cpp
struct State {
  template <class T> int get() const { return 0; }
};
struct Ref { State *p; State *operator->() const { return p; } };
template <class T> int has(Ref s) { return s->get<T>(); }
int helper() { return 0; }
int use(Ref s) { return helper() + has<int>(s); }
```

Result (both revisions): `not_waived [{rule r2, cause "unsupported
kiln/spec-row-miss", kind operands, keys 1}]`, finding `has<int>(Ref)::<operands>`
at 5:24.

The other two header families have the same shape:

- `spec_row_miss_error_h.cpp` (llvm/Support/Error.h:601,
  `Expected<T>::errorIsA<ErrT>()`: `(*getErrorStorage())->template isA<ErrT>()`
  through `std::unique_ptr::operator->`): finding
  `Expected<int>::errorIsA<Pause>() const::<operands>` at 5:27.
- `spec_row_miss_orc_core_h.cpp` (llvm/ExecutionEngine/Orc/Core.h:1687,
  `ExecutionSession::callSPSWrapper`: `EPC->callSPSWrapper<SPSSignature,
  WrapperCallArgTs...>(...)` through `std::unique_ptr::operator->`, with a
  pack): finding `Session::call<void (int), int, int>(int, int)::<operands>`
  at 5:40.

Controls (both **verified**, no miss): the same call through a raw pointer
(`spec_row_miss_control_raw_pointer.cpp`), and a non-template member called
through the same `operator->` with a dependent argument
(`spec_row_miss_control_non_template_member.cpp`). A call
`s->get<int>()` outside any template is verified too. So the miss needs all
three: overloaded `->`, a member template-id with explicit arguments, a
dependent context rebuilt at instantiation.

### Why the frame is not "discarded"

Inferred, not observed (no dump): the call is rebuilt while the enclosing
function template specialization is instantiated (`has<int>`), a
`FrameKind::FunctionSpec` frame (or a keyed scope), which
`classify_active_spec_miss_frame` (`kiln_sema/src/written_specs.rs`) maps to
`Instantiation`. Nothing here is a SFINAE attempt; the program is valid
and the call is chosen. So the expected dump line is
`frame=instantiation` with `spec=has<int>@5:24`: a real instantiation in
which the member template-id after the overloaded `->` gets no
specialization row. Which recording site leaves it uncovered was not
determined.

### Command to print the Kiln record

```
kiln++ -std=c++17 -fsyntax-only -fkiln-written-refs -fkiln-written-ref-keys \
  -fkiln-dump-written-refs spec_row_miss.cpp | grep spec-miss
```

(Slip parses with written-ref keys on.) Flags taken from the driver's option
table; not run here.

### Frame-class counts over the 137 commands

Not available: Slip's shards keep only the resulting cause (gate vs
waivable), not the frame. 137 commands carry at least one non-discarded
miss; 30 others carry only `DiscardedNoKey` misses (waived, all in
`llvm/IR/PassManagerInternal.h`). Of the 118 listed findings of the gate
class (findings are capped per command; 43 commands list any), 96 sit in
ProgramState.h, 1 in Error.h, 1 in Orc/Core.h, the rest in the main files
(`NSErrorChecker.cpp` `hasFlag<T>`/`setFlag<T>`, `DynamicType.cpp`,
`ExprEngine.cpp`, `TaggedUnionModeling.h`, ...), all of which call
`state->get<T>(...)`/`set<T>(...)`.

## Group 2: `DEFAULT_ARG_PENDING` on an explicit specialization

### Kiln fact

`ParamData::flags` bit `DEFAULT_ARG_PENDING` (`kiln_ast/src/decl.rs`):

```
/// The parameter has a default argument whose tokens are parsed late
/// (in-class member functions, [class.mem]/7); `default_arg` is set
/// when parsing finishes.
pub const DEFAULT_ARG_PENDING: u16 = 4;
```

The bit is never cleared; the state is the pair `default_arg == None` and
bit set. Kiln sets it on four paths:

1. **Instantiation** (`defer_default_args`, `templ/subst/decls.rs`): "The
   default arguments of pattern function `pat` on `f`, recorded to be
   instantiated at their first use ([temp.inst]/12, clang
   `setUninstantiatedDefaultArg`)". Filled by `instantiate_lazy_default`
   at the first use.
2. **Redeclaration merging** (`decl.rs`, `MergedDefault::Deferred`): a
   declaration that writes no default inherits a default that is still
   deferred on the earlier declaration. An explicit specialization
   `template <> ... f<X>(...)` redeclares the specialization made while
   matching it, whose default is deferred by path 1.
3. **Late parsing** (`DefaultArg::Unparsed`, and local classes'
   `defer_local_default_args`): pending until the class (outermost local
   class) is complete; module/PCH images have a similar pending set
   (`bmi_image/protoparams.rs`).
4. **Failed instantiation** (`reset_failed_default_arg`): a use tried to
   instantiate the default and failed with an error; `default_arg` is taken
   back to None and the bit stays.

### The two LLVM sites are explicit specializations (path 2)

- `llvm/include/llvm/Transforms/Scalar/LoopPassManager.h:485-488`:
  `template <> inline FunctionToLoopPassAdaptor
  createFunctionToLoopPassAdaptor<LoopPassManager>(LoopPassManager &&LPM,
  bool UseMemorySSA, bool UseBlockFrequencyInfo, bool UseBranchProbabilityInfo)`;
  the primaries (lines 448 and 467, two enable_if-constrained overloads) have `= false` on the three `bool`s.
- `llvm/lib/CodeGen/EdgeBundles.cpp:74-77`: `template<> raw_ostream
  &WriteGraph<>(raw_ostream &O, const EdgeBundles &G, bool ShortNames,
  const Twine &Title)`; the primary (`llvm/Support/GraphWriter.h:359`) has
  `ShortNames = false, Title = ""`.

Slip treats an explicit specialization as a declaration that is not
instantiated, so it expects a written default and reads the pair as
"missing". Kiln's own AST dumper already treats an explicit
specialization's default as inherited (`inherited_function_spec_default`,
`kiln_ast/src/dump/mod.rs`).

### Programs

`default_arg_pending.cpp` (path 2, default never used):

```cpp
template <class T> int f(T t, bool b = false) { return b ? 1 : 0; }
template <> int f<int>(int t, bool b) { return b ? 2 : 3; }
int helper() { return 0; }
int use() { return helper(); }
```

Result (both revisions): `not_waived [{rule r1, cause "unaccounted
ParamData/flags-default-arg-pending", kind indeterminate, keys 1}]`, finding
`f<int>(int, bool)` at 5:17, node `specialisation` (line 5 in the file,
which has a 3-line comment on top).

Variants (results from slip at both revisions):

- `default_arg_pending_uses_default.cpp` (path 2, a call `f(1)` uses the
  default): **verified**. Expected pair: `default_arg` set (the instantiated
  `false`), bit still set.
- `default_arg_pending_implicit_instantiation.cpp` (path 1, an implicit
  instantiation `f<int>` whose call passes every argument): **verified**.
  Expected pair: None + bit set, but Slip does not read a default on an
  instantiated declaration, so it does not refuse.
- `default_arg_pending_failed_default.cpp` (path 4, explicit specialization
  plus a use whose default `T::value` fails for `int`): Kiln reports the
  error `type 'int' cannot be used prior to '::' because it has no members`
  at 1:39 (clang 19 gives the same, with "in instantiation of default
  function argument expression for 'f<int>' required here" at 4:31). Slip
  stops at the error, so no verdict. Expected pair: None + bit set.

Command to print the pair (Kiln side; not run here, no binary):

```
kiln++ -std=c++17 -fsyntax-only -fkiln-written-refs -fkiln-written-ref-keys \
  -Xclang -ast-dump default_arg_pending.cpp
```

(or whatever AST dump the Kiln driver offers; the dumper hides an explicit
specialization's inherited default.)

### Does the pair mean "never used in this translation unit"?

For paths 1 and 2 at the end of a valid translation unit: yes. C++
[temp.inst] instantiates a default argument of a function template
specialization only when a call uses it, and an explicit specialization
takes its defaults from the primary ([temp.expl.spec] forbids writing them).
Kiln fills `default_arg` at the first use (path 1) and the explicit
specialization's own parameter shares that deferred default (path 2; the
variant that uses it is verified). The other ways to keep the pair:
path 4 always comes with an error in the translation unit; path 3 is
transient (pending until the class completes) except in module/PCH images,
not checked here. Friend declarations were not checked.
