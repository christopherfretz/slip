# A class that stays and names as friend something that moves

A class `S` stays in `legacy` (a dependency declares it). Its friend moves to `acme`. Can the friend declaration be
respelled, `friend class ::acme::M;`, so that the move does not stop at the friendship?

Measured with clang++ 19, g++ 13 and g++ 14 at C++17, C++20 and C++23, Slip `01ba21a98e`, Kiln `93c1f65b6`, x86_64 Linux.
Each program has two source files, is built, linked and run, and the exit value compared. Each exists with a dependency
that opens `acme` and with one that does not: no value and no verdict differed.
Verify and the engine always read clang++ 19 command lines.

Files: `forms.md` (every form, compiler, standard, verdict and error), `programs/` (the value changes),
`friend-only/` (a right image that verify refuses), `seed/` (the shape of LLVM's IR library), `drivers/`.

## 1. Which forms can be respelled

All of them, except a friend defined in the class (its name cannot be qualified: an error in all nine builds).
A qualified friend declares nothing, so something must be declared ahead of `S`:

- a class, function or template of the namespace: a forward declaration in `acme` is enough. For a function: the same
  signature, `constexpr`, `noexcept`, `static`, `extern "C"`; no default arguments; parentheses around the name
  (`friend R (::acme::f)(S&);`, else `R ::acme` is read as one name when R is a class);
- a member function, a constructor, a nested class: the whole class, not only `class M;`.

A friend that is NOT respelled declares a new class `legacy::M`, and `acme::M` has no access.

## 2. Five ways to change a value (`programs/`)

"Right" images give the old value. In 4, "not parsed" is the Kiln error of section 5.

| Directory | Program | Before -> after | Verify | Right image, verify |
|---|---|---|---|---|
| 1 | a call finds the friend through its argument; `acme` is not associated with `legacy::S` | 2 -> 1 | refused | call qualified: verified. `using ::acme::f;` left in `legacy`: verified (with `placed` lines) |
| 1 | the same, the call is in a template of another namespace | 2 -> 1 | refused | using-declaration: verified |
| 1 | `a == b`, S converts to int, the built-in `==` takes over | 2 -> 1 | refused | using-declaration: verified. Written `acme::operator==(a, b)`: refused |
| 1 | the friend was defined in the class and is moved out | 2 -> 1 | refused | call qualified: refused, `changed f` (section 3) |
| 2 | the declaration ahead makes the class name visible | 1 -> 2 | refused | the other name qualified: verified |
| 2 | the same for a function | 1 -> 2 | refused | the same: verified |
| 3 | the default argument is written on the declaration ahead | 1 -> 2 | refused | left on the definition, the call qualified: verified |
| 4 | no such function ahead, so a template of its name takes the friendship (C++20) | 1 -> 2 | not parsed | function declared ahead: refused, `changed f` (section 3) |
| 4 | the same, the template is the dependency's | 17 -> 27 | not parsed | function declared ahead: verified |
| 4 | the same, `S` is a class template | 1 -> 2 with clang, 1 with g++ | refused | none found |
| 5 | the friend is not respelled, and the class only asks for the access | 7 -> 1 | refused | respelled: verified |

Verify accepted none of the wrong images. The `placed` lines: `placed legacy::<using ::acme::f>` and
`placed legacy::<shadow acme::f(const legacy::S &)>`.

## 3. Right images that verify refuses

**`friend-only/`: a file sees the friend declaration, not the class.** `b.cpp` includes `s.h` and not `m.h`.

```
sh friend-only/verify.sh <slip> <new directory>
verdict not_verified | observers {'plan': 2, 'selected': 2, 'verified': 1, 'mismatch': 1}
changed | legacy::M | field class | before s.h:3:43 | after s.h:3:24 | observers 1, first b.cpp

sh friend-only/verify.sh <slip> <new directory> "changed legacy::M"
verdict not_verified | outcome_verdict verified_by_outcome | observers {'plan': 2, 'selected': 2, 'verified': 2}
```

Reason, from the digest specification (`0-friend`, "`Undeclared` only if every declaration of the entity is"), not tested by a
change: before, the only declaration of `M` in `b.cpp` is the friend declaration; the forward declaration ends that. The
`changed` line excuses any difference of `M`. The same for a function, and for a class friend of `S<T>`.

Others (`drivers/friend_only.py`, `more_lines.py`, `cause.py`):

- a class template or function template whose first declaration is the friend: `derived_changed legacy::M<int>`, field
  `specialisation`, also in the file that sees the template. A `changed` line does not help. For the class template it also happens
  when nothing moves and only `template <class T> class M;` is added ahead. Not when `S` is itself a class template;
- `S<T>` with `friend int f(S<T>&);`: `changed legacy::S`, `removed` and `added` friend declaration. The namespace rule is not
  applied to the function the friend names. Accepted by outcome with four lines. `friend int f<>(S<T>&);` is verified.

A few rows of `forms.md` show only `stale`: there the rules file did not name that stayer. With it named: verified.

## 4. The seed of LLVM's IR library (`seed/`)

`Rng` in a read-only earlier library has a private constructor and `friend class Module;`. `Module` has the friend
`ListTraits<Function>`, and so has `Function`. (LLVM: `RandomNumberGenerator`, `Module`, `SymbolTableListTraits`, `Function`; the real chain has
more links between.) `python3 seed/run.py <slip> <new directory>`; `--closed-world --placement-assumptions`:

| Input | Engine, all three modes and standards | Stay | Verify of the image by hand |
|---|---|---|---|
| `before` (`Module` has `friend class ListTraits<Function>;`) | ends `refusal_free`, 3 of 6 move | `Module` (S7, tied to `Rng`), `ListTraits` (S7, tied to `Module`), `Function` (S7, tied to `ListTraits`) | verified |
| `qualified` (one line changed: `friend class legacy::ListTraits<legacy::Function>;`) | ends `refusal_free`, 5 of 6 move | `Module` | verified |

All rows: `seed/result.txt`; the engine's patches: `seed/engine-before.patch`, `seed/engine-qualified.patch`.

- The dependency's line cannot be edited, so `Module` stays in every image.
- **Only an unqualified friend ties.** `friend_ties` in `slip_refactor/src/relocate/mod.rs` skips a friend whose binding is `Qualified`, and
  the engine respells such a friend already (`friend class acme::ListTraits<acme::Function>;`, without a leading `::`).
  The one line `friend class ListTraits<Function>;` in `Module` decides between three stayers and one.
- `hand/` is the image by hand of `before`: only `Module` stays, its friend respelled. Value kept, verified.
- The value is 14 before and after in every image.

## 5. The Kiln error

```cpp
namespace acme { template <class T> int f(T& t); }
class S { friend int (::acme::f)(S&); int v = 7; };   // the friend is acme::f<S>
namespace acme { template <class T> int f(T& t) { return t.v; } }
int main() { S s; return acme::f(s); }                // 7
```

`friend declaration of 'f' does not match any declaration in namespace 'acme'`. All three compilers accept it at all three
standards, with and without the parentheses ([temp.friend]/1: a qualified name that finds no function takes a matching
template). Written `f<>`, Kiln accepts it. No move is needed to meet this.
In a class template (`friend int ::acme::f(S<T>&);`) clang gives the access, g++ 13 and 14 do not (`v` is private); `f<>` works in all.

## 6. NOT tried

- LLVM itself with respelled friends, and how many of its friend edges have the shape of `friend-only/` or of the templates.
- A change of the engine or of verify. `hand/` is written by hand; no engine wrote a forward declaration for a friend.
- A cycle where a member is the friend and its class needs `S` complete.
- The using-declaration for a friend that was defined in the class; what it does to other lookups in `legacy`.
- The seed with a forward declaration missing ahead of `Module`, or with `Module` seen by a file that does not see `ListTraits`.
- A friend in a nested class, a local class or a partial specialization; a friend enumeration's class key; attributes; a friend declared by a macro.
- An inline namespace in `acme`; modules; precompiled headers; verify and the engine on g++ command lines; other platforms.
- Whether the `changed` line hides a wrong image.
- The values of `friend-only` forms with a `requires` clause; section 3's forms with g++ as the reader.

## Run

```
python3 drivers/run.py <slip> <output directory> forms      # then: values, using_left, friend_only, more_lines, cause
python3 drivers/write.py table <output directory>/forms.json
python3 drivers/write.py values <directory>
```

`run.py` needs `clang++-19`, `g++-13` and `g++-14` on the path. `SLIP_HARNESS=1` is set by `seed/run.py` for `slip migrate run`.
