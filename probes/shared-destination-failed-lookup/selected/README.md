# The lookup finds a function, and the attempt fails after it

The program of the folder above, with an owned `legacy::toJSON(const T &)` that
returns `int`. The call in the default template argument selects it, `is_same`
is false, and the deduction fails: before the move and after it.

A record of a lookup that selects a function has the routes of that function
only. A candidate that was tried and lost is in none of its fields. What shows
that the read-only part of `acme` takes part is the key of the namespace itself.

`run.sh <slip binary> <standard> <form>` prints the values with clang++ 19,
g++ 13 and g++ 14 before the move, after a whole move by hand, and in what each
mode publishes. The forms are the read-only part of `acme`:

- `empty`: nothing. A right program.
- `not-viable`: `int toJSON(void *);`. A right program: the candidate changes nothing.
- `tried`: `int toJSON(const Starts<int> &);`. To try it instantiates
  `Starts<int>`, which starts one static member ahead of another. The whole move
  changes the value from 7 to 50.

## Ends

Slip `22edb9cda`, front end `93c1f65b6`. C++17, C++20 and C++23 and the three
compilers alike.

| form | before | whole move | ordinary | `--site-ladders` | `--judged-control` |
|---|---|---|---|---|---|
| `empty` | 7 | 7 | published, 7 | `reader_not_accepted`, nothing | `rejected`, nothing |
| `not-viable` | 7 | 7 | published, 7 | `reader_not_accepted`, nothing | `rejected`, nothing |
| `tried` | 7 | **50** | **published, 50** | `reader_not_accepted`, nothing | `rejected`, nothing |

The wrong value of the ordinary mode is cured by #445 (`917462b1e`, run at C++17
and C++20): no mode publishes `tried` there.

A digest that writes the namespace and the routes as mapped, because the class
that brought the namespace in is mapped, makes the records of `tried` equal, and
all judging modes then publish 50. `tried` is the test that such a rule must pass.
