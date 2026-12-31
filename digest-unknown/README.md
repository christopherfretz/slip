# Programs that the one pass leaves without a verdict (WP-1035)

Measured on `work/wp-1018-drop-old-loop-body` at `a5b1864d2`, with the front end it pins
(`kiln/` at `60cbf58e9`). Nothing is cured here and nothing here is for landing.

`slip migrate run` is one judged pass. When it cannot say that a reader means the same, it
publishes nothing. These are the seven shapes of that kind that the tests of WP-1018 name, each
with the record that stops it, the place that declines, and whose it is.

**7 programs: front end 3, here 2, right to refuse 2, limit 0; anonymous union outside the moved
root stops a reader: yes, if live code of the reader uses it; `using enum` outside: no; images
right: 5 of 7.**

## The table

| | program | (a) smallest | (b) what declines | (c) whose | (e) image, before -> after |
|---|---|---|---|---|---|
| 1 | anonymous union at namespace scope | `1-union-minimal`, 3 lines | `NotCovered(anonymous union outside a class)`, `kiln_sema/src/outcome/class.rs:418` | front end | right, 4 -> 4 |
| 2 | `using enum` at namespace scope | `2-using-enum-minimal`, 2 lines | `no key says whether legacy::E moves: ContentKeyed`, `outcome_map.rs:156` | here | right, 4 -> 4 |
| 3 | C linkage redeclared in the target | `3-c-linkage-minimal`, 4 lines and a header of 2 | `InvalidStay`, `movement.rs:237`, asked by `outcome_map.rs:149`; and `DerivedChanged a.cpp:3` | right to refuse; the `digest_unknown` beside it is here | **wrong, 4 -> 3** |
| 4 | a friend declared in a local class | `4-friend-minimal`, 4 lines | `Unkeyable(Unsupported)`, `outcome/local.rs:377` and `:400` | front end | right, 3 -> 3 (the test's program 28 -> 28) |
| 5 | a lambda in a signature or in a template argument | `5-signature-return-minimal`, `5-signature-member-parameter-minimal`, `5-value-argument-*-minimal`, 2 lines each | `RefersToUnkeyable(Local)`, `outcome/local.rs:1115` | front end | right, 7 -> 7, all five |
| 6 | a module unit in the plan | `6-header-units-minimal`, 5 lines and one `.cppm` of 1 | guard G1, `header_units`, `transform/guard.rs:190` | here | right, 2 -> 2 (image taken from the run without the `.cppm`) |
| 7 | `--only` leaves a unit out | `7-only-a-left-out-reader-names-the-moved`, 1 and 2 lines | `incomplete_verification`, `sweep/control.rs:153` | right to refuse | **wrong: the left out unit no longer compiles or links** (image taken from the run with every unit) |

"Before -> after" is the exit code of the program with clang++ 19 and with g++ 14; the two
agree everywhere.

(d) The same construct outside the moved root:

- **Anonymous union: yes, it stops the reader.** At global scope, in the target, in another
  namespace of a read-only header and in an unnamed namespace, all the same. It does so only if
  live code of the reader uses a member (or the union has an initializer that runs at the start).
  A read-only header that only declares one, or whose inline function that reads it is not used, is
  no obstacle.
- **`using enum`: no.** At global scope, in another namespace, in a read-only header, and even in
  `legacy` itself inside a read-only header, the run publishes. Only a `using enum` that stands in
  an owned file, directly in the moved root, stops it.

## 1. Anonymous union at namespace scope: front end

```cpp
static union { int i; };
namespace legacy { int g() { return 0; } }
int main() { i = 4; return i; }
```

`digest_unknown m.cpp:3`: `3 live row(s) are not equal, first function main() unknown: source:
NotCovered(anonymous union outside a class)`. The union and its variable are
`Unkeyable(UnnamedClass)`.

- Slip decides in `slip_cli/src/migrate_run/second/digests.rs` (`Digested::against`): one live row
  of the reader without a digest makes the reader `digest_unknown`.
- The front end declines in `Walker::field_of_anonymous` (`outcome/class.rs:414`):
  `let Some(outer) = class_of(ast, inner) else { return Err(fact("anonymous union outside a class")); };`.
  The identity key declines in `bmi_ast/inst/identity/written.rs:39`:
  `return self.fail(UnkeyableReason::UnnamedClass);`.
- `kiln/spec/sema.md`, "Anonymous member objects", states it: "One at namespace scope is not
  covered [...] A position among the unnamed unions of the namespace would name it, but no unit
  key has one."

What the digest would have to cover: a key for the unnamed union at namespace scope and for its
variable, for example its namespace and its position among the unnamed unions there, or the name of
its first member (which is unique in the namespace); and with that key, the path of a member.

What is not affected (all publish): an anonymous union in a class, moved or not, in a class
template, with a member that is not trivial, and one in a function.

Two neighbours:

- `1-union-in-a-function-not-trivial`: an anonymous union in a function whose member has a
  constructor or destructor that is not trivial is `digest_unknown` too, wherever the function is:
  `outcome/local.rs:933`, "anonymous union with a member that is not trivial". Front end.
- `1-union-in-the-moved-root`: with the union itself in `legacy`, a use `legacy::i` from outside
  is **not respelled**. The image does not compile (`sema_undeclared_var_use m.cpp:2`), with either
  compiler. The refusal is right, the image is Slip's. A key for the union does not cure this one.

## 2. `using enum` at namespace scope: here

```cpp
namespace legacy { enum class E { a = 4 }; using enum E; }
int main() { return int(legacy::a); }
```

`digest_unknown` without a place, `source: no key says whether legacy::E moves: ContentKeyed`. The
front end is not asked at all: Slip gives up while it writes the list of what stays.

- `sides()` in `slip_refactor/src/relocate/requalify/outcome_map.rs` asks `Keys::key_id` of every
  owned declaration directly in the moved root. A `UsingEnum` is keyed by its content, so the
  answer is `NoKey::ContentKeyed` (`slip_digest/src/query.rs:267`; "no declaration can name one
  across a change"). `sides()` skips `NoKey::NotAUnit` ("What has no place of its own is on no
  list") and returns an error for every other reason (line 154 to 157).
- `placed_declarations` (`requalify/world.rs:72`) leaves out the other kinds of this sort,
  `UsingDirective`, `StaticAssert` and `Empty`, but not `UsingEnum`, nor `FileScopeAsm`:
  `2-sibling-asm`, `asm("");` in `legacy`, ends the same way.
- A read-only file is not affected, since `!keys.owned(unit)` is asked first.

All shapes of the tests end so: c++20 and c++23, a plain `enum`, unused, used from a reopened
namespace, and kept by the policy. In a class, and as `using E::a;`, it publishes.

**Tried:** a local build in which `sides()` also skips `ContentKeyed` publishes all eight programs
that stopped here and the `asm` one, with the right value. That says that the question is the cause.
It does not say that skipping is the right cure. In `2-using-enum-kept-by-policy` the enumeration
moves and the `using enum` stays, respelled `using enum ::acme::E`, and that is right; a program in
which such a stay changes the meaning, so that the digest has to say *different*, was not made.

## 3. C linkage redeclared in the target: right to refuse

```cpp
// dep/dep.h, read-only
namespace acme { extern "C" int cf(int, int = 3); }
// a.cpp
namespace legacy { extern "C" int cf(int x, int y) { return x + y; } }
namespace app { template <class T> int f(T t) { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }
int main() { return app::f(1); }
```

The image writes `acme::cf(t)`, which finds the default argument: the program returns 3 and not 4.
`DerivedChanged a.cpp:3` says so, and it alone would refuse the run.

The `digest_unknown` beside it is a gap of its own, and it is **here**: `source: the front end
refuses the move of the plan: InvalidStay`.

- `sides()` takes `ast.entity_key(d)`, the first declaration of the entity. For a function with C
  linkage that is the one in `acme`, in a read-only file, so `!keys.owned(unit)` makes it a stay
  (`outcome_map.rs:149`). It is never asked whether that first declaration is under the moved root.
- The front end refuses such a list: `movement.rs:237`, `if !under_namespace(ast, id, &self.moved)?`,
  `InvalidStay`: "The stay is not a member of a selected namespace." It is right to.

So harmless programs stop as well, with 4 -> 4: `3-c-linkage-only-the-redeclaration`,
`-no-default-argument`, `-default-argument-no-requires`, `-in-another-namespace` and
`-declared-in-both-headers`. The condition is: first declared in some **namespace** of a
**read-only** file, and declared again in the moved root. First declared at global scope (the usual
C header), or in an owned file, or after the one in `legacy`: published.

**Tried:** the same local build also skips an entity whose first declaration is not under the moved
root. The five harmless programs publish with the right value. The program above and that of the test
are still refused, now with `digest_different` in place of `digest_unknown`, beside `DerivedChanged`.

## 4. A friend declared in a local class: front end

```cpp
int h() { return 3; }
int l() { int h(); struct L { friend int h(); }; return h(); }
namespace legacy { int g() { return 0; } }
int main() { return l(); }
```

`digest_unknown m.cpp:2`, `source: Unkeyable(Unsupported)`. The test has it in a lambda, with part
of it kept by the policy. Neither the lambda, nor the policy, nor the moved root matters.

- `local_class` (`outcome/local.rs:918`) writes every member of a class in a function's body through
  `local_decl`. There `K::Friend` and `K::FriendTemplate` (line 377) are in the last arm (line 400):
  `=> Err(UnknownReason::Unkeyable(UnkeyableReason::Unsupported))`.
- A friend of a class at namespace scope is no obstacle (`4-friend-of-a-namespace-class`).
- `friend struct X;` without `::` names a class of the function itself and reads
  `Unkeyable(Local)`; `kiln/spec/sema.md` lists that one among its measured examples.

What the digest would have to cover: a friend declaration in a local class. What it names is
written where it is used, as for the using-declarations that the arm before writes as nothing. If
the friend grants access that a constant or an overload depends on, that is in the expression too.

The other two parts of the test, a class that befriends the closure type and one that befriends a
local class of the lambda, give no gap: alone they are published (`4-closure-befriended-all-move`,
`4-local-class-befriended-all-move`).

## 5. A lambda in a signature or in a template argument: front end

```cpp
namespace legacy { inline decltype([] { return 7; }) g() { return {}; } }
int main() { return legacy::g()(); }
```

```cpp
namespace legacy { template <auto F> int q() { return F(); } inline int g() { return q<[] { return 7; }>(); } }
int main() { return legacy::g(); }
```

`digest_unknown`, `source: RefersToUnkeyable(Local)` and `Unkeyable(Local)`. The `using enum` in the
bodies of the test does not matter, nor does the moved root (`5-signature-return-outside`,
`5-value-argument-outside`, `5-value-argument-in-a-read-only-header`).

- A closure is named by its owner and its ordinal among the types that the owner declares.
  `Ordinals::get` (`outcome/local.rs:1115`) gives `UnkeyableReason::Local` when it is not in that
  list. `type_declarations` (line 1171) makes the list: "Count type declarations only, never
  references." It walks the body, the constructor initializers, a parameter's default argument, and
  the initializer of a field or variable. The type of a parameter, a return type and the arguments
  of a template-id are not among these.
- `kiln/spec/sema.md` lists `return t<[] { return 1; }>();` and `decltype([] { return 1; }) x;`
  as `RefersToUnkeyable(Local)`.
- That line 1115 is the one that answers is read from the code and the reason, not traced.

What the digest would have to cover: an ordinal for closures in the types of a declarator (return
type, parameter types) and in written template arguments. A closure that is an ordinary argument,
`q([] { return 7; })`, or a named variable, `q<l>()`, is covered today and publishes.

## 6. A module unit in the plan: here

```cpp
// guard.cppm: extern int untouched;
namespace legacy {
int a() { return 1; }
int s() { return 1; }
}
int main() { return legacy::a() + legacy::s(); }
```

With `stay legacy::s()`. The run ends `pass_abandoned`, `no image: header_units`; it judges nothing
and lists no conflict. No digest is asked.

- Guard G1 (`slip_cli/src/transform/guard.rs`): "an edit set with an insertion edit is refused when
  any observer of the plan, selected or not, has a command-line argument or a main file by which
  clang may know a header unit or a module map". `EXTENSIONS` has `.cppm`. The reducer refuses the
  set (`transform/reduce.rs:177`, `slip_reduce::reduce_guarded`).
- One such unit is enough, not nine, and it need not contain a module or an `import`.
- It takes an insertion. `6-header-units-one-everything-moves`, where every edit is a replacement,
  publishes beside the same `.cppm`. A partial move splits the namespace, and that inserts.

The image that the guard withholds is right: the run without the `.cppm` makes the same edits and
returns 2 -> 2. `spec/edits.md` §4.2 says what the guard waits for: "stands in for it until apply
stops lexing". A project with one module unit gets no partial move at all.

## 7. `--only` leaves a unit out: right to refuse

```cpp
// a.cpp, the only one selected and owned
namespace legacy { int f() { return 4; } }
// b.cpp, left out
namespace legacy { int f(); }
int main() { return legacy::f(); }
```

`incomplete_verification`, `not compared: 1 reader(s) that --only or --limit leaves out`.
`Engine::start` (`migrate_run/sweep/control.rs:153`): `if !complete { return
Ok(Err("incomplete_verification".into())); }`, before any image is made.

With the image of `a.cpp` and `b.cpp` as it was, the program does not link. In the program of the
test, `user.cpp` is left out and no longer compiles: `no member named 'sibling' in namespace
'legacy::cl'`. With every unit in the run both publish and are right.

If the left out unit has nothing to do with the move, the refusal costs a harmless run
(`7-only-minimal`, 4 -> 4). Slip cannot know that without reading it.

## The runs

```
SLIP=<the built slip> python3 run_case.py --keep --work <empty directory> [1-7]-*
```

`run_case.py` writes a compile database (`clang++-19 -std=c++20 -I<src> -c <file>`) and runs, with
`SLIP_HARNESS=1`:

```
slip migrate run --from legacy --to acme -j 1 --db src/compile_commands.json --owned src
  --readonly src/dep --store store --patch final.patch --vfs vfs.json --declared declared.decl
  --summary summary.json --relative-to src --rounds-dir rounds --policy policy
  --judged-control --closed-world --outcome-digest only
```

Beside `src/`, a case has `policy`, `std`, `owned`, `options` and others where it needs them (see the head of
the script). `run/end.json` has the stop reason, the causes, the digest's reasons and the exit codes.
The programs of the tests and the smallest ones also have `conflicts.txt`, `conflicts.json`, the lines
of the summary (`summary-lines.json`), what the run said, its log, and `image.diff`.

The image is the candidate overlay that the run leaves in its store, also when it is refused. For 6
and 7 there is none, and `image-from` names the run it is taken from. Clang 19.1.7, g++ 14.2.

Differences from the tests: a `main` was added to the first and the sixth program, so that they run.
The seventh runs from the compile database, where the test gives `--plan` of an earlier run.

96 programs: the shapes of the tests (`*-as-in-the-test*`), the smallest (`*-minimal`), and variants.

## Not found

- A program for 2 in which a `using enum` that stays changes what the reader means. The cure for 2
  needs one, to show that the digest still sees it when Slip does not list the declaration.
- Whether 1 occurs in real code outside a class. No corpus was searched.
