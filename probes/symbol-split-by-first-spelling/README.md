# A respelled name splits the symbol of another template

Main at `daaebf90b6`. A published patch can give one function two symbols, with
no diagnostic. The program then has another value, or does not link.

`has` stays in `legacy::md`, `kas` moves to `acme::md`, and both write
`detail::Info<X>::value` in the same return type. In the image one of the two is
written `detail::Info` and the other with a full path. clang writes a dependent
expression into the symbol as it was spelled, and equal types are one type in a
unit, so the first spelling in the unit names both functions. In `m.cpp` that is
the spelling of `has`, in `b.cpp` (which does not see `has`) that of `kas`. So
`kas<int>` has another symbol in each unit. g++ writes the entity, not the
spelling, and has one symbol.

Verification accepts the image because every name denotes the right entity. It
compares bindings, not symbols. `spec/migrate.md` names this limit (WP-4464) and
says that the product refuses the shapes; these programs are not refused.

It needs no policy and no macro: a template that moves away from a read-only
library is enough (`owned-first`), and what is respelled can have the type
anywhere, not only in a signature.

## Programs

Each folder has `source/` (`source/dep` is read-only), the `policy` if there is
one, and `image/`, the published result. The image is the same for every mode
and standard that publishes.

| Folder | What stays, and what is respelled | `kas` |
|---|---|---|
| `policy` | `has` by the policy; the name in `has` becomes `::acme::md::detail::Info` | inline, a local static, used in both units |
| `read-only-macro` | `has` and `detail::Info`, no policy: a read-only macro writes a name in the body of `has`; the name in `kas` becomes `::legacy::md::detail::Info` | the same |
| `nothing-stays` | control: nothing stays, no name in a return type is respelled | the same |
| `extern-template` | as `policy` | `extern template` in `k.h`, instantiated in `b.cpp` |
| `owned-first` | `kas` and `detail::Info` are a read-only library's; `has` moves and has the type in its body, where it becomes `::legacy::md::detail::Info` | as in `policy`, but it stays |
| `library-first` | control: the same, but `m.cpp` reads the library's header with `kas` before `has.h` | the same |

## Values

clang++ 19 / clang++ 22 / g++ 13 / g++ 14, x86_64. C++17, C++20 and C++23 give
the same row.

| Folder | Published by | Before | After |
|---|---|---|---|
| `policy` | ordinary, ladders, engine | 19 / 19 / 19 / 19 | **14 / 14** / 19 / 19 |
| `read-only-macro` | ordinary; ladders and engine publish nothing | 19 / 19 / 19 / 19 | **14 / 14** / 19 / 19 |
| `nothing-stays` | ordinary, ladders, engine | 19 / 19 / 19 / 19 | 19 / 19 / 19 / 19 |
| `extern-template` | ordinary, ladders, engine | 114 / 114 / 114 / 114 | **no link / no link** / 114 / 114 |
| `owned-first` | ordinary, ladders, engine | 19 / 19 / 19 / 19 | **14 / 14** / 19 / 19 |
| `library-first` | ordinary, ladders, engine | 19 / 19 / 19 / 19 | 19 / 19 / 19 / 19 |

## The symbols of `kas<int>` in the image

From `nm`, C++20. clang++ 19 and 22 give the same names, and so do g++ 13 and 14.

`policy` (and `extern-template`, where `m.o` has it undefined):

    clang++ m.o  _ZN4acme2md3kasIiEENSt9enable_ifIXeqgssr4acme2md6detail4InfoIT_EE5valueLi4EEiE4typeEi
    clang++ b.o  _ZN4acme2md3kasIiEENSt9enable_ifIXeqsr6detail4InfoIT_EE5valueLi4EEiE4typeEi
    g++ both     _ZN4acme2md3kasIiEENSt9enable_ifIXeqsrNS0_6detail4InfoIT_EE5valueLi4EEiE4typeEi

`read-only-macro`:

    clang++ m.o  _ZN4acme2md3kasIiEENSt9enable_ifIXeqsr6detail4InfoIT_EE5valueLi4EEiE4typeEi
    clang++ b.o  _ZN4acme2md3kasIiEENSt9enable_ifIXeqgssr6legacy2md6detail4InfoIT_EE5valueLi4EEiE4typeEi
    g++ both     _ZN4acme2md3kasIiEENSt9enable_ifIXeqsrN6legacy2md6detail4InfoIT_EE5valueLi4EEiE4typeEi

`nothing-stays`:

    clang++ both _ZN4acme2md3kasIiEENSt9enable_ifIXeqsr6detail4InfoIT_EE5valueLi4EEiE4typeEi
    g++ both     _ZN4acme2md3kasIiEENSt9enable_ifIXeqsrNS0_6detail4InfoIT_EE5valueLi4EEiE4typeEi

## Which positions are written as spelled

Measured by hand with both clang versions, C++20 (the last point also C++17 and
C++23): a function template with the name spelled `detail::` and with the full path.

- The symbol changes: `Info<X>::value` in `enable_if`, in an array bound or in the
  type of a template parameter, the same through an alias template, a variable
  template `var<X>`, a call `f(X())` of a template or an overloaded function in
  `decltype`, `Info<X>::fn(X())` in `decltype`, a `requires` clause.
- It does not change: `Info<X>` as a parameter type, `typename Info<X>::type`,
  `sizeof(Info<X>)`, a call of a function that is not overloaded, a default
  template argument, the function's own `noexcept`, a constrained parameter `C X`, the body.
- Only a whole type is shared between two templates. `enable_if_t<A, void>` and
  `enable_if_t<A, int>` with the same `A` do not take each other's spelling.

## Run it again

    python3 run.py <slip> <work dir> [<folder>...]

It needs `clang++-19`, `clang++-22`, `g++-13`, `g++-14`, `nm` and `patch`, prints
one line per program, standard and mode, and says whether the image is the one
kept here.

## Count candidates in a published run

    python3 count.py <run dir> [<old>:<new>]

It reads the text of the published overlay (`vfs.json` in the run dir), with the
sources and blobs still in place, and the include order of the units
(`compile_commands.json`, run through `clang++ -E -H`). Its first lines say what it
counts and what it can't see. The old count looked at signatures only and finds
nothing in `owned-first`; the wide count follows it.

Writers that can split a symbol, `same type` (`python3 count.py policy legacy:acme`):

| Folder | Old count | Wide count |
|---|---|---|
| `policy`, `read-only-macro`, `extern-template` | 1 | 1 |
| `owned-first` | 0 | 1 |
| `library-first`, `nothing-stays` | 0 | 0 |
