# The second look at a qualifier behind a member access, at the instantiation

Clang looks the first name of `h.p->legacy::B::m()` up again when the template
is instantiated: the object's class then has its bases, and a member of that
class with the name wins over the namespace found at the definition. The front
end keeps the namespace it found at the definition and does not look again, so
it calls another function than Clang does. The missing record is the
instantiation's own row for the qualifier and for the member it names, with
the entity that the second look finds.

GCC does not look again. The front end takes GCC's answer at both levels of
Clang compatibility it was asked for, 19 and 22.

## Programs

In both, `C<T>` derives from `T`, and `Hides` is that base. `h.p` is a data
member of a class that is a member of the template. An image is its source
with the namespace `legacy` renamed to `acme`.

- `base-hides-old-root`: the base has a member class named `legacy`. The
  rename changes Clang's value.
- `base-hides-new-root`: the base has a member class named `acme`. The rename
  changes Clang's value.
- `control`: the qualifier is the template parameter. The front end does write
  a row for the instantiation here.

The same expression on `this` gives the same value with every compiler.

## Values, C++20

| program | clang++ 19.1.7 | clang++ 22.1.8 | g++ 13.3.0 | g++ 14.2.0 | the front end calls (levels 19 and 22) |
|---|---|---|---|---|---|
| `base-hides-old-root.source` | 50 | 50 | 4 | 4 | `legacy::B::m` (4) |
| `base-hides-old-root.image` | 4 | 4 | 4 | 4 | `acme::B::m` (4) |
| `base-hides-new-root.source` | 1 | 1 | 1 | 1 | `legacy::B::m` (1) |
| `base-hides-new-root.image` | 2 | 2 | 1 | 1 | `acme::B::m` (1) |
| `control` | 3 | 3 | 3 | 3 | `A::m` (3) |

The front end's column is read from the call in its IR.

## Rows of the front end

Kiln `69eb598d4f`, `kiln -fsyntax-only -std=c++20 -fclang-compat=19
-fkiln-dump-written-refs <file>`. Level 22 prints the same bytes for all five
files. An instantiation's row is one with `spec=`.

`base-hides-old-root.source.cpp`, line 12. At the definition:

```
12:14-12:15  member  'p' -> C::H::p@9:17 in=C::g@10:7 would-be-dep
12:17-12:23  nns  'legacy' -> legacy@1:11 in=C::g@10:7 def-only=dependent-base,base=yes:ord(::->legacy@1:11)
12:25-12:26  nns  'B' -> legacy::B@2:8 q=12:17 in=C::g@10:7 def-only=dependent-base,base=yes:qual(legacy@1:11->legacy::B@2:8)
12:28-12:29  member  'm' -> legacy::B::m@2:16 q=12:25 in=C::g@10:7 would-be-dep
```

At the instantiation `C<Hides>::g`: no row. Clang's choice is `legacy::OB::m`.

`base-hides-old-root.image.cpp`, line 12. At the definition:

```
12:14-12:15  member  'p' -> C::H::p@9:17 in=C::g@10:7 would-be-dep
12:17-12:21  nns  'acme' -> acme@1:11 in=C::g@10:7 def-only=dependent-base,base=yes:ord(::->acme@1:11)
12:23-12:24  nns  'B' -> acme::B@2:8 q=12:17 in=C::g@10:7 def-only=dependent-base,base=yes:qual(acme@1:11->acme::B@2:8)
12:26-12:27  member  'm' -> acme::B::m@2:16 q=12:23 in=C::g@10:7 would-be-dep
```

At the instantiation `C<Hides>::g`: no row. Clang's choice is `acme::B::m`.

`base-hides-new-root.source.cpp`, line 13. At the definition:

```
13:14-13:15  member  'p' -> C::H::p@10:17 in=C::g@11:7 would-be-dep
13:17-13:23  nns  'legacy' -> legacy@1:11 in=C::g@11:7 def-only=dependent-base,base=yes:ord(::->legacy@1:11)
13:25-13:29  nns  'Base' -> legacy::Base@4:11 q=13:17 in=C::g@11:7 def-only=dependent-base,base=yes:qual(legacy@1:11->legacy::Base@4:11)
13:31-13:32  member  'm' -> legacy::B::m@2:16 q=13:25 in=C::g@11:7 would-be-dep
```

At the instantiation `C<Hides>::g`: no row. Clang's choice is `legacy::B::m`.

`base-hides-new-root.image.cpp`, line 13. At the definition:

```
13:14-13:15  member  'p' -> C::H::p@10:17 in=C::g@11:7 would-be-dep
13:17-13:21  nns  'acme' -> acme@1:11 in=C::g@11:7 def-only=dependent-base,base=yes:ord(::->acme@1:11)
13:23-13:27  nns  'Base' -> acme::Base@4:11 q=13:17 in=C::g@11:7 def-only=dependent-base,base=yes:qual(acme@1:11->acme::Base@4:11)
13:29-13:30  member  'm' -> acme::B::m@2:16 q=13:23 in=C::g@11:7 would-be-dep
```

At the instantiation `C<Hides>::g`: no row. Clang's choice is `acme::OB::m`.

`control.cpp`, line 9. At the definition and at the instantiation:

```
9:17-9:18  nns  'T' -> T@5:17 in=C::g@7:7
9:20-9:21  member  'm' -> (dependent) q=9:17 in=C::g@7:7 dep-lookup=type-member
9:20-9:21  member  'm' -> A::m@4:16 spec=C<A>::g@7:7
```
