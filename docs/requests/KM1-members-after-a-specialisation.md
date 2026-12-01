# KM1 — the openings a namespace's members are listed in

A request from Slip to Kiln. Status: **draft, not sent** (WP-221,
2026-11-30). Kiln is frozen until Thursday 2026-12-03; the coordinator
sends this with the Thursday batch. Kiln was read at Slip's pin. This is
a defect report: Kiln's records disagree with each other.

## 1. The Slip need

Slip moves the text of a namespace's members between openings
(`spec/migrate.md` §2.2). It reads, for each opening of a namespace, the
declarations written in it: `DeclArena::members(opening)`, the lexical
members of that `Namespace` declaration, and each one's
`DeclExtent::full`. A declaration written inside another declaration (a
member function in a class body) is covered by the enclosing one's text,
so no wrap lands inside it. That holds only if every declaration written
directly in an opening is listed in that opening.

## 2. The defect

```cpp
namespace legacy {
template <class T> struct C;
template <> struct C<char>;          // first declaration of C<char>
}
namespace legacy {
template <> struct C<char> {         // its definition, in a later opening
  static int f() { return 1; }       // a member function defined in the body
};
struct B { using t = int; };         // any declaration after it
inline int g() { return 2; }
}
```

At Slip's pin, with the two openings as `N1` and `N2`:

- `members(N1)` is `C`, `C<char>` and `g` (read with `B` left out; with
  `B` in, `B` is missing from `N2` the same way). `members(N2)` is empty.
- `g`'s lexical context is `N1`, though `g` is written in `N2` and its
  `DeclExtent::full` lies in `N2`'s body.

Each part is needed:

- With no member function defined in `C<char>`'s body (`{ int x; }`),
  `g` is listed in `N2`, but `C<char>`'s definition is still missing
  from `members(N2)` (WP-221 review, finding 4): the specialisation's
  definition reuses the `DeclId` whose lexical context is `N1`, whereas
  a plain class's redeclaration is listed in `N2`.
- With no earlier declaration of `C<char>` (the definition is its first
  declaration), they are listed correctly.
- A plain class `struct A;` in `N1` and `struct A { int f() { return 1; } };`
  in `N2` is listed correctly.
- It does not depend on files: one file or two (`N1` in an included
  header) behave the same.

So after an explicit specialisation's definition completes a declaration
made in an earlier opening, and its body holds a member function
definition, every later declaration of the opening gets the earlier
opening as its lexical context. That is likely the context saved or
restored around the class's late-parsed member function bodies (the
specialisation's lexical parent is `N1`).

This shape is everywhere in libc++ 19: `__fwd/string.h` declares
`char_traits<char>` and friends; `__string/char_traits.h` defines them
with member functions, then `__char_traits_base`, the out-of-line
members of `char_traits<char16_t>` and `char_traits<char32_t>`, and the
`__str_find` family. Kiln lists all of them in `__fwd/string.h`'s opening
of `std::__1`, and nothing in `char_traits.h`'s opening but the
redeclaration of `char_traits`. Every libc++ TU that includes `<string>`
(through `<vector>`, `<memory>` and the like) has it.

## 3. What Slip does until then

Slip fails the extract closed, with no workaround (ledger row 94):

- `unit_unknown: member_outside_its_declaration` when a declaration
  written inside a class or function body is reached for an opening that
  does not list the enclosing declaration
  (`crates/slip_refactor/src/relocate/members.rs`, Pass 3b,
  `written_inside_declaration`).
- `unit_unknown: overlapping_members` when the enclosing declaration's
  text is recorded with the member's (`__char_traits_base` and its
  `using char_type = _CharT;`).

Before WP-221 the first case was a wrong answer: `f`'s text was recorded
as `C<char>`'s, so `stay legacy::C` wrapped `f` alone inside the class
body. Tests: `slip_refactor --test relocate_render`
`render_wp221_kiln_km1_fails_closed` (one file, two files, libc++'s
shape) and the ignored `render_wp221_kiln_km1_renders`, which is the
outcome this request is for.

## 4. The request

1. `lexical_ctx(d)` is the opening `d` is written in, and `members(N)`
   lists exactly the declarations written directly in opening `N`, in
   every case above.
2. A Kiln test with the reproduction above, run in one file and with
   `N1` in an included header.

When this lands at Slip's pin:

- `render_wp221_kiln_km1_renders` loses its `#[ignore]`.
- `render_wp221_kiln_km1_fails_closed` changes to assert that each case
  extracts.
- Ledger row 94 is deleted.
- Slip's check stays as an invariant: a declaration written inside
  another declaration is never a member of an opening.
