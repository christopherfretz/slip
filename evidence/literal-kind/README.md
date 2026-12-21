# Stringized runtime arguments in two assertion forms

At Slip afc852622 with Kiln 107764d22, two small changes to the context of
a stringized argument turn the location query from `Decays` to `Unknown`.
The requested answer is `Decays` in both cases, restricted to situations
where Kiln can prove the same runtime pointer use. A cast on its own does
not prove that property.

The common C++17 input is

```cpp
namespace old { int get(int); }
bool check(const char*, int);
struct Matcher { bool operator()(const char*, int) const; };
#define APPLY(v) check(#v, v)
#define CALL(x) APPLY(old::get(x))
void body(int x) { CALL(x); }
```

Each row changes only the replacement list of `APPLY`. The second image
renames the namespace to `acme` and spells the call `::acme::get(x)`.
The observed answers agree before and after this change.

| Replacement list | Observed | Requested |
|---|---|---|
| `check(#v, v)` | Decays | Decays |
| `Matcher()(#v, v)` | Unknown | Decays |
| `if (check(#v, v)) return` | Decays | Decays |
| `if (const bool ok = check(#v, v)) return` | Unknown | Decays |
| `(void)sizeof(#v)` | LengthObserved | LengthObserved |

The first four examples pass the literal to an ordinary runtime function
whose first explicit parameter is `const char*`. Each has exactly one
candidate and no template, constant evaluation or array reference. In the
last control the array bound is observable and there is no decay.

Run the [example](../../crates/slip_kiln/examples/literal_kind.rs) and
compare against the [recorded output](records.txt).

```sh
cargo run --quiet -p slip_kiln --example literal_kind | diff -u evidence/literal-kind/records.txt -
```

Each line gives the case, sole function definition, sole literal, literal
bytes, immediate implicit casts and result of
`stringized_literal_kind(session, loc)`. IDs are local to each parse.
The function definition identifies the enclosing `body` by construction.
The query at this pin accepts a location and supplies no holder ID. This
probe tests the Kiln classification alone. It does not establish why any
larger translation unit passes or fails verification.
