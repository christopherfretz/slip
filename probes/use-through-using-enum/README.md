# A scoped enumerator used through a using-declaration of the old namespace

```cpp
// dep/acme.h, read-only
namespace acme { enum class N { a = 7 }; }
// m.cpp
#include "dep/acme.h"
namespace legacy { using enum ::acme::N; }
int use() { return int(legacy::a); }
namespace legacy { inline int same() { return 0; } }  // an unrelated mover in the same file
int far();
int main() { return use() + legacy::same() + far(); }
// far.cpp: an unrelated mover in another file
namespace legacy { inline int other() { return 0; } }
int far() { return legacy::other(); }
```

`relocate legacy => ::acme`. The image written by hand returns 7 like the source, with g++ 13, g++ 14 and clang 19, and `slip verify` accepts it. No mode publishes it: `legacy::a` is not respelled.

`run.py` writes the programs, builds and runs each source, each image written by hand and each published image with the three compilers, and runs `slip verify` and the three modes. `results.txt` is its output with slip at cbc65175bf. `using-enum/` and `enumerator/` hold the sources of the two programs that fail for different reasons.

```sh
SLIP=<slip binary> python3 run.py [part of a name...]
```

## Which forms

All 87 sources and all 87 images written by hand return 7 with the three compilers, and so does everything published. Each form was run with the name used outside `legacy`, only inside it, and not at all, at C++20 and C++23, and at C++17 where the form exists. The standards agree everywhere.

| In `legacy` | Used outside | Used only inside, or not used |
| --- | --- | --- |
| `using enum ::acme::N;`, `N` scoped | **not respelled** | moves |
| `using enum ::other::N;`, `N` scoped, outside the destination | **not respelled** | moves |
| `using ::acme::N::a;`, `N` scoped | **not respelled** | moves |
| `using enum ::acme::N;`, `N` unscoped | moves | moves |
| `using ::acme::a;`, a function, a variable or a type | moves | moves |
| `using ::other::a;`, enumerator of an unscoped enumeration outside the destination | moves | moves |
| `using ::acme::a;`, enumerator of an unscoped enumeration | **verify refuses the right image** | **verify refuses the right image** |
| none (`::acme::a` written out; enumerator, variable) | moves | moves |

So it is not every use through a using-declaration, and not only `using enum`: it is a **scoped enumerator** named through either kind of declaration, whatever namespace the enumeration is in. The enumerator of an unscoped enumeration is a second fault, with another cause.

## What each mode does

"File" is `m.cpp`, with the unrelated mover in it.

| Form | Mode | Stop reason | Published | Lost |
| --- | --- | --- | --- | --- |
| `using enum`, `N` scoped (both) | engine | `rejected` | nothing | the whole run |
| | ladders | `refusal_free` | `far.cpp` | the file |
| | ordinary | `verify_rejected` | nothing | the whole run |
| `using ::acme::N::a;` | engine | `rejected` | nothing | the whole run |
| | ladders | `refusal_free` | `far.cpp` | the file |
| | ordinary | `refusal_free` | `far.cpp`, and `m.cpp` but for the using-declaration and its use | the using-declaration |
| `using ::acme::a;`, `a` unscoped | engine | `rejected` | nothing | the whole run |
| | ladders | `refusal_free` | `far.cpp` | the file |
| | ordinary | `refusal_free` | `far.cpp` | the file |

The other forms publish the whole move in all three modes.

## First refusal, and the next

**Scoped enumerator.** The planner refuses the one site `legacy::a`: `spell_rejected`, with the detail `requal_not_namespace_member`, counted as `rq_unemitted`. Before a respelling, Slip asks the front end who owns the written name (`RequalSession::projected_ref_owner`). For a name found through a using-declaration, the front end answers with that declaration's namespace only if the session moves it. Otherwise it answers with the owner of the entity, and a scoped enumerator is no member of a namespace. This cause is read from the code; no changed build was tried.

The site then needs a pin. For `using ::acme::N::a;` the using-declaration is the pin, and an ordinary run keeps it in place. A `using enum` is no unit that can be pinned (`m4.rq.pin_none.no_unit_holder`).

What refuses next, for `using enum` in an ordinary run: the first round refuses its edit set and freezes `m.cpp`. The second round plans the two edits of `far.cpp` only, and `legacy::same` is the only unit it lists as staying. Verify then cannot judge `m.cpp`, though the image does not change it: "unverifiable: pre-image: its digests are not those of the map shard". So the unrelated `far.cpp` is lost too. The ladders publish it.

If the site were respelled, nothing else should refuse these programs: verify accepts the image written by hand, and with the use inside `legacy` the same declaration and the same movers are published.

**Enumerator of an unscoped enumeration.** The planner writes the site. Verify then reports the using-declaration as removed and added (`legacy::<using ::acme::a>`, `acme::<using ::acme::a>`, `no_pair`), and nothing else. The declaration's key names the namespace of its qualifier by the entity found. The parent of an enumerator is its enumeration, which is no namespace, so the route counts as unknown and the key takes every view of `acme`. The image has one view more than the source. This cause too is read from the code.
