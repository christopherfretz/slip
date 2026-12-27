# The programs of the 30 tests that are red at the trial pin

Extracted from Slip at commit `f3751ae444db96aabe7846236084df5e2008c75f`: the tests listed in `probes/pin-802-handover/red-expected.md`, in that order. The quotations are from `docs/wp/WP-802.md` at the same commit. Nothing was compiled or run for this file.

## Contents

**Group 1: waits for WP-6640 (21)**

- [1](#t1) `attempts::failed_adl_lookup_carries_the_associated_namespace`
- [2](#t2) `failed_attempts::complete_failed_alias_default_and_nttp_type_are_compared`
- [3](#t3) `failed_lookup::a_built_in_operator_beside_an_empty_destination_is_refused`
- [4](#t4) `failed_lookup::a_function_behind_a_failed_operand_is_refused`
- [5](#t5) `failed_lookup::a_function_declared_behind_the_use_is_refused_however_it_is_declared`
- [6](#t6) `failed_lookup::a_function_declared_behind_the_use_is_refused_however_the_check_is_used`
- [7](#t7) `failed_lookup::a_function_in_another_namespace_of_the_move_is_refused`
- [8](#t8) `failed_lookup::a_function_in_the_destination_of_a_second_line_is_refused_only_beside_the_first`
- [9](#t9) `failed_lookup::a_function_in_the_namespace_the_class_leaves_is_refused_beside_the_destination`
- [10](#t10) `failed_lookup::a_function_the_unit_declares_behind_the_use_is_refused`
- [11](#t11) `failed_lookup::a_lookup_that_many_directives_lead_to_is_refused`
- [12](#t12) `failed_lookup::a_right_image_is_refused_if_a_dependency_opens_the_destination`
- [13](#t13) `failed_lookup::an_image_that_every_compiler_changes_is_refused`
- [14](#t14) `failed_lookup::an_operator_of_the_destination_beside_a_built_in_one_is_refused`
- [15](#t15) `failed_lookup::known_wrong_gcc_looks_a_name_up_where_clang_does_not`
- [16](#t16) `failed_lookup::one_program_of_each_family_ends_the_same_at_the_other_standards`
- [17](#t17) `failed_lookup::the_same_programs_are_accepted_if_nothing_else_opens_the_destination`
- [18](#t18) `wp318_verify_compares_complete_failed_matches`
- [19](#t19) `wp291_member_pointer::wp291_wp4282_variable_partial_member_pointer_is_refused`
- [20](#t20) `wp493::wp493_e_bitmask_in_inline_member_default`
- [21](#t21) `wp493::wp493_e_bitmask_in_inline_member_local`

**Group 2: certificates lost at another place (4)**

- [22](#t22) `wp386_k2_optional_eq_verified_since_kiln_wp5139`
- [23](#t23) `wp391_nested_attempts_left`
- [24](#t24) `wp391_nested_outer_callee_changed`
- [25](#t25) `cases::render_wp221_libcxx_class_traits_has_xxx`

**Group 3: right programs that the trial pin loses (5)**

- [26](#t26) `failed_lookup::wp802_an_unrelated_function_in_the_destination_is_published`
- [27](#t27) `wp630_kept_root::wp630_a_trait_whose_failed_attempt_vanishes_moves`
- [28](#t28) `wp630_known_base::wp630_known_loss_a_harmless_dependent_base_keeps_the_file`
- [29](#t29) `wp630_known_base::wp802_a_specialization_whose_base_hides_nothing_moves`
- [30](#t30) `wp630_known_base::wp802_an_alias_that_no_specialization_rebinds_moves`

## How to read a case

- "Before" is the program as written; "after" or "the image" is the program after the move.
- "What verify must say" is the end that the test expects of `slip verify`, for the image in which all of the namespace moved: `verified` (the records of both sides agree), `by outcome` (accepted with equal undecided rows), or the reasons of a refusal, each with the number of keys. `derived_changed 1` is one key whose substitution row differs. `unaccounted substitution/unaccounted 1` is one key whose attempt has no complete account. `unaccounted substitution/row-unresolved 1` is one key with a row that names something undeclared.
- The values are exit codes of the program. The tests build each program and its image with clang++ 19 and with g++ 14 and compare them with the numbers given.
- In the tests of `failed_lookup` (group 1) the program text is written by a generator, `crates/slip_cli/tests/common/failed_lookup.rs`. The texts here are its output, computed by a transcription of the generator into another language. Every string constant of the transcription was compared with the source; the assembled texts were not compared with a run of the test.
- Where a compatibility level is not named, the test does not set one, and the front end's default for the named compiler applies.

## Group 1: waits for WP-6640 (21)

The text of the work package on the group:

> Two causes of a lost certificate are a regression, to be cured by Kiln WP-6640: the bare argument in front of the failure in a partial specialization of a variable template, and a member behind a failed qualifier (`typename T::type::missing`, or `type` in `typename V<decltype(hit(T()))>::type`).

> No wrong image is accepted in them. In 161 programs of `failed_lookup` (C++20, and one of each family at C++17; C++23 was not run) none goes from refused to accepted, 23 go from verified to accepted by outcome, and 9 go from accepted to refused. Those 9 are of `known_wrong_gcc_looks_a_name_up_where_clang_does_not`: GCC changes their value, so the refusal is right (Kiln WP-5745, shown by the same two merges). `wp318_…` goes from verified to accepted by outcome; the other three stay refused with an undecided row in place of a changed one.

### Shapes of the 21

(a) a partial specialization of a variable template, an argument in front of the failing one; (b) a class-template detector whose substitution fails behind a qualifier; (c) an argument written by a macro. Read from the program text, not measured.

| Test | Shape | Note |
|---|---|---|
| [1](#t1) | (a) |  |
| [2](#t2) | (a) | inside it `typename T::first::missing`, so not sure that (a) is the only place |
| [3](#t3) | (b) |  |
| [4](#t4) | (b) | other shapes too: 2 of 16 programs: a requires-clause, a concept |
| [5](#t5) | (b) |  |
| [6](#t6) | (b) |  |
| [7](#t7) | (b) |  |
| [8](#t8) | (b) |  |
| [9](#t9) | (b) |  |
| [10](#t10) | (b) |  |
| [11](#t11) | (b) |  |
| [12](#t12) | (b) | other shapes too: 1 of 31 programs: a concept |
| [13](#t13) | (b) | other shapes too: 2 of 6 programs: a function template's return type, a requires-expression |
| [14](#t14) | (b) |  |
| [15](#t15) | (b) | other shapes too: 8 of 17 programs: deduction of a function template, a requires-expression |
| [16](#t16) | (b) | other shapes too: 1 of 13 programs: deduction of a function template |
| [17](#t17) | (b) | other shapes too: 1 of 20 programs: a concept |
| [18](#t18) | (b) | by reading; another argument stands behind the failed one, so not sure |
| [19](#t19) | (a) | by reading |
| [20](#t20) | (b) | by reading |
| [21](#t21) | (b) | by reading |

Totals: (a) 3, (b) 18, (c) 0, another shape 0. Six of the 18 also contain programs of another shape, as noted. In `failed_lookup` the failing part in front of `::type` is mostly a call or an operand (`miss(T())`), not a member name. No program of the 21 has an argument written by a macro; that form is test 25.

<a id="t1"></a>

### 1. `attempts::failed_adl_lookup_carries_the_associated_namespace`

- Crate `slip_digest`, test binary `subst_partial_match`; defined at `crates/slip_digest/tests/subst_partial_match/attempts.rs:308`.
- Facts: C++20, no other option. `NS` is `n` before and `m` after; the declared rule pairs `m` with `n`. One file, nothing read-only.
- Asserts: the unit has exactly one failed partial match, with an account of 0 (nothing uncounted), exactly one lookup row, no entity found, and an argument-dependent lookup of one namespace and one class. The pair of images must be `Verified`.
- At the trial pin: "These tests show it and are not turned:" No more is said of this test alone. The cause that `red-expected.md` gives is: the argument in front of the failure in a partial specialization of a variable template counts.
- Shape: (a), `result<T, Void<decltype(pick(T{}))>>` with `T` in front.

`main.cpp (before)`:

```cpp
namespace n { struct X {}; }
template<class...> using Void = void;
template<class T, class> constexpr bool result = false;
template<class T> constexpr bool result<T, Void<decltype(pick(T{}))>> = true;
bool use() { return result<n::X, void>; }
```

`main.cpp (after)`:

```cpp
namespace m { struct X {}; }
template<class...> using Void = void;
template<class T, class> constexpr bool result = false;
template<class T> constexpr bool result<T, Void<decltype(pick(T{}))>> = true;
bool use() { return result<m::X, void>; }
```

The test's text begins with one empty line, left out here.

<a id="t2"></a>

### 2. `failed_attempts::complete_failed_alias_default_and_nttp_type_are_compared`

- Crate `slip_digest`, test binary `subst_additional_kinds`; defined at `crates/slip_digest/tests/subst_additional_kinds/failed_attempts.rs:42`.
- Facts: C++20, no other option. The rule pairs namespace `m` (after) with `n` (before). One file, nothing read-only.
- Forms: three kinds of attempt, and for each kind these images of the template below. `NS` is the namespace, `BASE` the base of `S`, `MEMBER` the member of `A::first`:
  - before: `n`, `A`, empty;
  - moved: `m`, `A`, empty (two empty lines in front of the text);
  - rebound: `m`, `B`, empty (two empty lines in front);
  - later success: `m`, `A`, `using missing = int;` (two empty lines in front).
- Asserts: in every image there is one substitution of the kind, with an account of 0; a failed one has 3 rows, no root and a point of failure. Before against moved is `Verified`. Before against rebound, and before against the later success, is a mismatch with a changed row for the attempt. If the test itself sets the account of the failed attempt to 1, that attempt and the partial match around it are both undecided.
- At the trial pin: "These tests show it and are not turned:" No more is said of this test alone. The cause that `red-expected.md` gives is the same as for test 1.
- Shape: (a), `pick<T, RESULT>` with `T` in front. The attempt inside it also asks for `typename T::first::missing`; that name is itself the one that fails.

`main.cpp (before), kind: alias`:

```cpp
namespace n {
struct A { struct first {  }; };
struct B { struct first {}; };
struct S : A {};
template<class...> using Void = void;
template<class T> using Try = Void<typename T::first, typename T::first::missing>;
template<class T, class = void> constexpr bool pick = false;
template<class T> constexpr bool pick<T, Try<T>> = true;
bool use() { return pick<S>; }
}
```

`main.cpp (before), kind: default argument`:

```cpp
namespace n {
struct A { struct first {  }; };
struct B { struct first {}; };
struct S : A {};
template<class...> using Void = void;
template<class T, class U = Void<typename T::first, typename T::first::missing>> struct Try {};
template<class T, class = void> constexpr bool pick = false;
template<class T> constexpr bool pick<T, Void<Try<T>>> = true;
bool use() { return pick<S>; }
}
```

`main.cpp (before), kind: type of a non-type parameter`:

```cpp
namespace n {
struct A { struct first {  }; };
struct B { struct first {}; };
struct S : A {};
template<class...> using Void = void;
template<class T, Void<typename T::first, typename T::first::missing>* N> struct Try {};
template<class T, class = void> constexpr bool pick = false;
template<class T> constexpr bool pick<T, Void<Try<T, nullptr>>> = true;
bool use() { return pick<S>; }
}
```

The template of the other images:

`main.cpp (template)`:

```cpp
namespace NS {
struct A { struct first { MEMBER }; };
struct B { struct first {}; };
struct S : BASE {};
template<class...> using Void = void;
PATTERN
template<class T, class = void> constexpr bool pick = false;
template<class T> constexpr bool pick<T, RESULT> = true;
bool use() { return pick<S>; }
}
```

| Kind | `PATTERN` | `RESULT` |
|---|---|---|
| alias | `template<class T> using Try = Void<typename T::first, typename T::first::missing>;` | `Try<T>` |
| default argument | `template<class T, class U = Void<typename T::first, typename T::first::missing>> struct Try {};` | `Void<Try<T>>` |
| type of a non-type parameter | `template<class T, Void<typename T::first, typename T::first::missing>* N> struct Try {};` | `Void<Try<T, nullptr>>` |

<a id="t3"></a>

### 3. `failed_lookup::a_built_in_operator_beside_an_empty_destination_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:248`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is. These are right images: refusing them is a stated limit. The reason counts the checks of the program.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X0<T, typename V<decltype(…), typename Box<T>::nope>::type>`; what fails is `Box<T>::nope`, behind the operand with the operator, and `type` stands behind that.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `comparisons` | 7 / 7 | 7 / 7 | `derived_changed 6` |
| `scoped` | 7 / 7 | 7 / 7 | `derived_changed 3` |
| `plain` | 7 / 7 | 7 / 7 | `derived_changed 25` |

#### 3, program `comparisons`

`dep/comparisons.h`:

```cpp
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`comparisons.cpp`:

```cpp
#include "dep/comparisons.h"
namespace legacy { enum class E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{}));
constexpr int value = sum != 7 * 6 ? 1 : seen == 0 ? 7 : seen == 6 ? 50 : 2;
int main() { return value; }
```

#### 3, program `scoped`

`dep/scoped.h`:

```cpp
#include <compare>
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() , lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() <=> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(&lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`scoped.cpp`:

```cpp
#include "dep/scoped.h"
namespace legacy { enum class E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{}));
constexpr int value = sum != 7 * 3 ? 1 : seen == 0 ? 7 : seen == 3 ? 50 : 2;
int main() { return value; }
```

#### 3, program `plain`

`dep/plain.h`:

```cpp
#include <compare>
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
constexpr int flag(Tag<6>);
constexpr int flag(Tag<7>);
constexpr int flag(Tag<8>);
constexpr int flag(Tag<9>);
constexpr int flag(Tag<10>);
constexpr int flag(Tag<11>);
constexpr int flag(Tag<12>);
constexpr int flag(Tag<13>);
constexpr int flag(Tag<14>);
constexpr int flag(Tag<15>);
constexpr int flag(Tag<16>);
constexpr int flag(Tag<17>);
constexpr int flag(Tag<18>);
constexpr int flag(Tag<19>);
constexpr int flag(Tag<20>);
constexpr int flag(Tag<21>);
constexpr int flag(Tag<22>);
constexpr int flag(Tag<23>);
constexpr int flag(Tag<24>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X6 { static constexpr int v = 7; };
template <class T> struct X6<T, typename V<decltype(lv<T>() , lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X7 { static constexpr int v = 7; };
template <class T> struct X7<T, typename V<decltype(lv<T>() <=> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X8 { static constexpr int v = 7; };
template <class T> struct X8<T, typename V<decltype(lv<T>() && lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X9 { static constexpr int v = 7; };
template <class T> struct X9<T, typename V<decltype(lv<T>() || lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X10 { static constexpr int v = 7; };
template <class T> struct X10<T, typename V<decltype(lv<T>() + lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X11 { static constexpr int v = 7; };
template <class T> struct X11<T, typename V<decltype(lv<T>() - lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X12 { static constexpr int v = 7; };
template <class T> struct X12<T, typename V<decltype(lv<T>() * lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X13 { static constexpr int v = 7; };
template <class T> struct X13<T, typename V<decltype(lv<T>() / lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X14 { static constexpr int v = 7; };
template <class T> struct X14<T, typename V<decltype(lv<T>() % lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X15 { static constexpr int v = 7; };
template <class T> struct X15<T, typename V<decltype(lv<T>() & lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X16 { static constexpr int v = 7; };
template <class T> struct X16<T, typename V<decltype(lv<T>() | lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X17 { static constexpr int v = 7; };
template <class T> struct X17<T, typename V<decltype(lv<T>() ^ lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X18 { static constexpr int v = 7; };
template <class T> struct X18<T, typename V<decltype(lv<T>() << lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X19 { static constexpr int v = 7; };
template <class T> struct X19<T, typename V<decltype(lv<T>() >> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X20 { static constexpr int v = 7; };
template <class T> struct X20<T, typename V<decltype(&lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X21 { static constexpr int v = 7; };
template <class T> struct X21<T, typename V<decltype(!lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X22 { static constexpr int v = 7; };
template <class T> struct X22<T, typename V<decltype(-lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X23 { static constexpr int v = 7; };
template <class T> struct X23<T, typename V<decltype(+lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X24 { static constexpr int v = 7; };
template <class T> struct X24<T, typename V<decltype(~lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`plain.cpp`:

```cpp
#include "dep/plain.h"
namespace legacy { enum E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v + X6<legacy::E>::v + X7<legacy::E>::v + X8<legacy::E>::v + X9<legacy::E>::v + X10<legacy::E>::v + X11<legacy::E>::v + X12<legacy::E>::v + X13<legacy::E>::v + X14<legacy::E>::v + X15<legacy::E>::v + X16<legacy::E>::v + X17<legacy::E>::v + X18<legacy::E>::v + X19<legacy::E>::v + X20<legacy::E>::v + X21<legacy::E>::v + X22<legacy::E>::v + X23<legacy::E>::v + X24<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{})) + __builtin_constant_p(flag(Tag<6>{})) + __builtin_constant_p(flag(Tag<7>{})) + __builtin_constant_p(flag(Tag<8>{})) + __builtin_constant_p(flag(Tag<9>{})) + __builtin_constant_p(flag(Tag<10>{})) + __builtin_constant_p(flag(Tag<11>{})) + __builtin_constant_p(flag(Tag<12>{})) + __builtin_constant_p(flag(Tag<13>{})) + __builtin_constant_p(flag(Tag<14>{})) + __builtin_constant_p(flag(Tag<15>{})) + __builtin_constant_p(flag(Tag<16>{})) + __builtin_constant_p(flag(Tag<17>{})) + __builtin_constant_p(flag(Tag<18>{})) + __builtin_constant_p(flag(Tag<19>{})) + __builtin_constant_p(flag(Tag<20>{})) + __builtin_constant_p(flag(Tag<21>{})) + __builtin_constant_p(flag(Tag<22>{})) + __builtin_constant_p(flag(Tag<23>{})) + __builtin_constant_p(flag(Tag<24>{}));
constexpr int value = sum != 7 * 25 ? 1 : seen == 0 ? 7 : seen == 25 ? 50 : 2;
int main() { return value; }
```

<a id="t4"></a>

### 4. `failed_lookup::a_function_behind_a_failed_operand_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:173`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails. Two of the 16 programs have another shape: `requires_clause` (a function template with a requires-clause) and `concept` (a concept used in a class template).

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `sum` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `comparison` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `call` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `alias` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `argument_after_alias` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `argument` | 7 / 7 | 7 / 50 | `unaccounted substitution/unaccounted 1` |
| `construction` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `condition` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `third` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `third_of_comma` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `third_argument` | 7 / 7 | 7 / 50 | `unaccounted substitution/unaccounted 1` |
| `extern_c` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `inline_namespace` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `using_declaration` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `requires_clause` | 7 / 7 | 7 / 50 | `unaccounted substitution/row-unresolved 1` |
| `concept` | 7 / 7 | 7 / 50 | `unaccounted substitution/row-unresolved 1` |

#### 4, program `sum`

`dep/sum.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`sum.cpp`:

```cpp
#include "dep/sum.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `comparison`

`dep/comparison.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype((T() == T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`comparison.cpp`:

```cpp
#include "dep/comparison.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `call`

`dep/call.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class U> auto wrap(U u) -> decltype(hit(u));
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + wrap(T()))>::type> { static constexpr int v = 9; };
```

`call.cpp`:

```cpp
#include "dep/call.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `alias`

`dep/alias.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class U> using al = decltype(hit(U()));
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + al<T>())>::type> { static constexpr int v = 9; };
```

`alias.cpp`:

```cpp
#include "dep/alias.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `argument_after_alias`

`dep/argument_after_alias.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class U> using al = decltype(miss(U()));
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(al<T>(), hit(T())))>::type> { static constexpr int v = 9; };
```

`argument_after_alias.cpp`:

```cpp
#include "dep/argument_after_alias.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `argument`

`dep/argument.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(miss(T()), hit(T())))>::type> { static constexpr int v = 9; };
```

`argument.cpp`:

```cpp
#include "dep/argument.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `construction`

`dep/construction.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(int(miss(T())) + int(hit(T())))>::type> { static constexpr int v = 9; };
```

`construction.cpp`:

```cpp
#include "dep/construction.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `condition`

`dep/condition.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) ? hit(T()) : 0)>::type> { static constexpr int v = 9; };
```

`condition.cpp`:

```cpp
#include "dep/condition.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `third`

`dep/third.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + T() + hit(T()))>::type> { static constexpr int v = 9; };
```

`third.cpp`:

```cpp
#include "dep/third.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `third_of_comma`

`dep/third_of_comma.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(flag(Tag{}) , miss(T()) , hit(T()))>::type> { static constexpr int v = 9; };
```

`third_of_comma.cpp`:

```cpp
#include "dep/third_of_comma.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `third_argument`

`dep/third_argument.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(miss(T()), T(), hit(T())))>::type> { static constexpr int v = 9; };
```

`third_argument.cpp`:

```cpp
#include "dep/third_argument.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `extern_c`

`dep/extern_c.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { extern "C" { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`extern_c.cpp`:

```cpp
#include "dep/extern_c.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `inline_namespace`

`dep/inline_namespace.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { inline namespace v1 { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`inline_namespace.cpp`:

```cpp
#include "dep/inline_namespace.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `using_declaration`

`dep/using_declaration.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace more { int hit(const K<int> &); }
namespace acme { using more::hit; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`using_declaration.cpp`:

```cpp
#include "dep/using_declaration.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `requires_clause`

`dep/requires_clause.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> constexpr int h(int) requires requires { miss(T()) + hit(T()); } { return 9; }
template <class T> constexpr int h(...) { return 7; }
template <class T> struct X { static constexpr int v = h<T>(0); };
```

`requires_clause.cpp`:

```cpp
#include "dep/requires_clause.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 4, program `concept`

`dep/concept.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> concept A = requires { miss(T()) + hit(T()); };
template <class T> struct X { static constexpr int v = A<T> ? 9 : 7; };
```

`concept.cpp`:

```cpp
#include "dep/concept.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

<a id="t5"></a>

### 5. `failed_lookup::a_function_declared_behind_the_use_is_refused_however_it_is_declared`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:167`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is. With g++ the images are wrong.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `template` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `inline_namespace` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `two_inline_namespaces` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `using_declaration` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `using_declaration_of_a_template` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `global_using_declaration` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `extern_c` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `linkage_block` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `friend` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `friend_made_visible` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `friend_of_a_template` | 7 / 7 | 7 / 9 | `derived_changed 1, unaccounted effects/injected-friend 1` |

#### 5, program `template`

`dep/template.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { template <class T> int hit(T); }
#endif
```

`template.cpp`:

```cpp
#include "dep/template.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/template.h"
int main() { return run(); }
```

#### 5, program `inline_namespace`

`dep/inline_namespace.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { inline namespace v1 { int hit(Any); } }
#endif
```

`inline_namespace.cpp`:

```cpp
#include "dep/inline_namespace.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/inline_namespace.h"
int main() { return run(); }
```

#### 5, program `two_inline_namespaces`

`dep/two_inline_namespaces.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { inline namespace v1 { inline namespace v2 { int hit(Any); } } }
#endif
```

`two_inline_namespaces.cpp`:

```cpp
#include "dep/two_inline_namespaces.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/two_inline_namespaces.h"
int main() { return run(); }
```

#### 5, program `using_declaration`

`dep/using_declaration.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace more { int hit(Any); }
namespace acme { using more::hit; }
#endif
```

`using_declaration.cpp`:

```cpp
#include "dep/using_declaration.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/using_declaration.h"
int main() { return run(); }
```

#### 5, program `using_declaration_of_a_template`

`dep/using_declaration_of_a_template.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace more { template <class U> int hit(U); }
namespace acme { using more::hit; }
#endif
```

`using_declaration_of_a_template.cpp`:

```cpp
#include "dep/using_declaration_of_a_template.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/using_declaration_of_a_template.h"
int main() { return run(); }
```

#### 5, program `global_using_declaration`

`dep/global_using_declaration.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
int hit(Any);
namespace acme { using ::hit; }
#endif
```

`global_using_declaration.cpp`:

```cpp
#include "dep/global_using_declaration.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/global_using_declaration.h"
int main() { return run(); }
```

#### 5, program `extern_c`

`dep/extern_c.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { extern "C" { int hit(Any); } }
#endif
```

`extern_c.cpp`:

```cpp
#include "dep/extern_c.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/extern_c.h"
int main() { return run(); }
```

#### 5, program `linkage_block`

`dep/linkage_block.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
extern "C++" { namespace acme { int hit(Any); } }
#endif
```

`linkage_block.cpp`:

```cpp
#include "dep/linkage_block.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/linkage_block.h"
int main() { return run(); }
```

#### 5, program `friend`

`dep/friend.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { struct H { friend int hit(Any); }; int hit(Any); }
#endif
```

`friend.cpp`:

```cpp
#include "dep/friend.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/friend.h"
int main() { return run(); }
```

#### 5, program `friend_made_visible`

`dep/friend_made_visible.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { struct H { friend int hit(Any); }; }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`friend_made_visible.cpp`:

```cpp
#include "dep/friend_made_visible.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/friend_made_visible.h"
int main() { return run(); }
```

#### 5, program `friend_of_a_template`

`dep/friend_of_a_template.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { template <class T> struct R { friend int hit(Any) { return 1; } }; }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
template struct acme::R<int>;
namespace acme { int hit(Any); }
#endif
```

`friend_of_a_template.cpp`:

```cpp
#include "dep/friend_of_a_template.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/friend_of_a_template.h"
int main() { return run(); }
```

<a id="t6"></a>

### 6. `failed_lookup::a_function_declared_behind_the_use_is_refused_however_the_check_is_used`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:151`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is. With g++ the images are wrong; `plain` and `destructor` are wrong with clang++ too.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `function` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `comparison` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `nested` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `member` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `member_template` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `friend` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `conversion` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `address` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `plain` | 7 / 9 | 7 / 9 | `derived_changed 5` |
| `destructor` | 7 / 9 | 7 / 9 | `derived_changed 5` |
| `virtual` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `explicit` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `two_namespaces` | 7 / 7 | 7 / 9 | `derived_changed 1` |

#### 6, program `function`

`dep/function.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`function.cpp`:

```cpp
#include "dep/function.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/function.h"
int main() { return run(); }
```

#### 6, program `comparison`

`dep/comparison.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(T() == T())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { bool operator==(Any, Any); }
#endif
```

`comparison.cpp`:

```cpp
#include "dep/comparison.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/comparison.h"
int main() { return run(); }
```

#### 6, program `nested`

`dep/nested.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int g(T) { return X<T>::v; }
template <class T> constexpr int f(T t) { return g(t); }
#else
namespace acme { int hit(Any); }
#endif
```

`nested.cpp`:

```cpp
#include "dep/nested.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/nested.h"
int main() { return run(); }
```

#### 6, program `member`

`dep/member.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> struct S { constexpr int f() const { return X<T>::v; } };
#else
namespace acme { int hit(Any); }
#endif
```

`member.cpp`:

```cpp
#include "dep/member.h"
namespace legacy { struct E { int v; }; }
int run() { return S<legacy::E>{}.f(); }
#define SECOND
#include "dep/member.h"
int main() { return run(); }
```

#### 6, program `member_template`

`dep/member_template.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
struct M { template <class T> constexpr int f(T) const { return X<T>::v; } };
#else
namespace acme { int hit(Any); }
#endif
```

`member_template.cpp`:

```cpp
#include "dep/member_template.h"
namespace legacy { struct E { int v; }; }
int run() { return M{}.f(legacy::E{}); }
#define SECOND
#include "dep/member_template.h"
int main() { return run(); }
```

#### 6, program `friend`

`dep/friend.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> struct S { friend constexpr int f(S) { return X<T>::v; } };
#else
namespace acme { int hit(Any); }
#endif
```

`friend.cpp`:

```cpp
#include "dep/friend.h"
namespace legacy { struct E { int v; }; }
int run() { return f(S<legacy::E>{}); }
#define SECOND
#include "dep/friend.h"
int main() { return run(); }
```

#### 6, program `conversion`

`dep/conversion.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> struct S { constexpr operator int() const { return X<T>::v; } };
#else
namespace acme { int hit(Any); }
#endif
```

`conversion.cpp`:

```cpp
#include "dep/conversion.h"
namespace legacy { struct E { int v; }; }
int run() { return S<legacy::E>{}; }
#define SECOND
#include "dep/conversion.h"
int main() { return run(); }
```

#### 6, program `address`

`dep/address.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`address.cpp`:

```cpp
#include "dep/address.h"
namespace legacy { struct E { int v; }; }
int run() { return (&f<legacy::E>)(legacy::E{}); }
#define SECOND
#include "dep/address.h"
int main() { return run(); }
```

#### 6, program `plain`

`dep/plain.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`plain.cpp`:

```cpp
#include "dep/plain.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/plain.h"
int main() { return run(); }
```

#### 6, program `destructor`

`dep/destructor.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> struct S { int *p; constexpr S(int *q) : p(q) { } ~S() { *p = X<T>::v; } };
#else
namespace acme { int hit(Any); }
#endif
```

`destructor.cpp`:

```cpp
#include "dep/destructor.h"
namespace legacy { struct E { int v; }; }
int run() { return [] { int r = 0; { S<legacy::E> s(&r); } return r; }(); }
#define SECOND
#include "dep/destructor.h"
int main() { return run(); }
```

#### 6, program `virtual`

`dep/virtual.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> struct S { constexpr virtual int f() const { return X<T>::v; } };
#else
namespace acme { int hit(Any); }
#endif
```

`virtual.cpp`:

```cpp
#include "dep/virtual.h"
namespace legacy { struct E { int v; }; }
int run() { return S<legacy::E>{}.f(); }
#define SECOND
#include "dep/virtual.h"
int main() { return run(); }
```

#### 6, program `explicit`

`dep/explicit.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`explicit.cpp`:

```cpp
#include "dep/explicit.h"
namespace legacy { struct E { int v; }; }
template int f<legacy::E>(legacy::E);
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/explicit.h"
int main() { return run(); }
```

#### 6, program `two_namespaces`

`dep/two_namespaces.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace other { template <class T> struct O { }; }
using other::O;

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`two_namespaces.cpp`:

```cpp
#include "dep/two_namespaces.h"
namespace legacy { struct E { int v; }; }
int run() { return f(O<legacy::E>{}); }
#define SECOND
#include "dep/two_namespaces.h"
int main() { return run(); }
```

<a id="t7"></a>

### 7. `failed_lookup::a_function_in_another_namespace_of_the_move_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:193`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails. In four programs the operand itself names a member of `T` (`typename T::Q()`, `T().q`), which does not fail.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `nested_type` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `nested_type_after_comparison` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `member` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `member_argument` | 7 / 7 | 7 / 50 | `unaccounted substitution/unaccounted 1` |
| `member_comparison` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `outer` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `completed_base` | 7 / 7 | 7 / 9 | `derived_changed 1` |

#### 7, program `nested_type`

`dep/nested_type.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace in { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`nested_type.cpp`:

```cpp
#include "dep/nested_type.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 7, program `nested_type_after_comparison`

`dep/nested_type_after_comparison.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace in { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype((T() == T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`nested_type_after_comparison.cpp`:

```cpp
#include "dep/nested_type_after_comparison.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 7, program `member`

`dep/member.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace in { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T().q))>::type> { static constexpr int v = 9; };
```

`member.cpp`:

```cpp
#include "dep/member.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 7, program `member_argument`

`dep/member_argument.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace in { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(miss(T()), hit(T().q)))>::type> { static constexpr int v = 9; };
```

`member_argument.cpp`:

```cpp
#include "dep/member_argument.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 7, program `member_comparison`

`dep/member_comparison.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace in { bool operator==(const K<int> &, const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype((T() == T()) || (T().q == T().q))>::type> { static constexpr int v = 9; };
```

`member_comparison.cpp`:

```cpp
#include "dep/member_comparison.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 7, program `outer`

`dep/outer.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); namespace in { } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(typename T::Q()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`outer.cpp`:

```cpp
#include "dep/outer.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 7, program `completed_base`

`dep/completed_base.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { namespace in { int hit(Any); } }
#endif
```

`completed_base.cpp`:

```cpp
#include "dep/completed_base.h"
namespace legacy { namespace in { struct B { }; } struct E; }
extern legacy::E *e;
int run() { return f(e); }
#define SECOND
#include "dep/completed_base.h"
namespace legacy { struct E : in::B { }; }
legacy::E *e = nullptr;
int main() { return run(); }
```

<a id="t8"></a>

### 8. `failed_lookup::a_function_in_the_destination_of_a_second_line_is_refused_only_beside_the_first`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:205`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: two lines, `relocate legacy => :: acme` and `relocate legacy2 => :: acme2`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table. `second_opened` must be `verified`, a stated wrong acceptance: g++ goes from 7 to 50. `empty` is a right image that is refused. The image is the unit with every `legacy` written `acme`, so `legacy2` becomes `acme2`; the header stays as it is.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `both_opened` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `completed_base` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `second_opened` | 7 / 7 | 7 / 50 | `verified` |
| `empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |

#### 8, program `both_opened`

`dep/both_opened.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
namespace acme2 { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`both_opened.cpp`:

```cpp
#include "dep/both_opened.h"
namespace legacy2 { struct F { }; }
namespace legacy { struct E { int v; using Q = legacy2::F; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 8, program `completed_base`

`dep/completed_base.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme2 { int hit(Any); }
#endif
```

`completed_base.cpp`:

```cpp
#include "dep/completed_base.h"
namespace legacy2 { struct B { }; }
namespace legacy { struct E; }
extern legacy::E *e;
int run() { return f(e); }
#define SECOND
#include "dep/completed_base.h"
namespace legacy { struct E : legacy2::B { }; }
legacy::E *e = nullptr;
int main() { return run(); }
```

#### 8, program `second_opened`

`dep/second_opened.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme2 { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`second_opened.cpp`:

```cpp
#include "dep/second_opened.h"
namespace legacy2 { struct F { }; }
namespace legacy { struct E { int v; using Q = legacy2::F; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 8, program `empty`

`dep/empty.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
namespace acme2 { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`empty.cpp`:

```cpp
#include "dep/empty.h"
namespace legacy2 { struct F { }; }
namespace legacy { struct E { int v; using Q = legacy2::F; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

<a id="t9"></a>

### 9. `failed_lookup::a_function_in_the_namespace_the_class_leaves_is_refused_beside_the_destination`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:213`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `sum` | 7 / 7 | 50 / 7 | `derived_changed 1` |
| `comparison` | 7 / 7 | 50 / 7 | `derived_changed 1` |
| `argument` | 7 / 7 | 50 / 7 | `unaccounted substitution/unaccounted 1` |
| `class_in_the_destination` | 7 / 7 | 50 / 7 | `derived_changed 1` |
| `using_declaration` | 7 / 7 | 50 / 7 | `derived_changed 1` |
| `template` | 7 / 7 | 50 / 7 | `derived_changed 1` |
| `late` | 7 / 7 | 9 / 7 | `derived_changed 1` |
| `late_comparison` | 7 / 7 | 9 / 7 | `derived_changed 1` |
| `late_template` | 7 / 7 | 9 / 7 | `derived_changed 1` |
| `late_using_declaration` | 7 / 7 | 9 / 7 | `derived_changed 1` |

#### 9, program `sum`

`dep/sum.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`sum.cpp`:

```cpp
#include "dep/sum.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 9, program `comparison`

`dep/comparison.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype((T() == T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`comparison.cpp`:

```cpp
#include "dep/comparison.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 9, program `argument`

`dep/argument.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(miss(T()), hit(T())))>::type> { static constexpr int v = 9; };
```

`argument.cpp`:

```cpp
#include "dep/argument.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 9, program `class_in_the_destination`

`dep/class_in_the_destination.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
namespace acme { struct Q { }; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`class_in_the_destination.cpp`:

```cpp
#include "dep/class_in_the_destination.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 9, program `using_declaration`

`dep/using_declaration.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace more { int hit(const K<int> &); }
namespace legacy { using more::hit; }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`using_declaration.cpp`:

```cpp
#include "dep/using_declaration.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 9, program `template`

`dep/template.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { template <class U = int> int hit(const K<int> &); }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`template.cpp`:

```cpp
#include "dep/template.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 9, program `late`

`dep/late.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace legacy { int hit(Any); }
#endif
```

`late.cpp`:

```cpp
#include "dep/late.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late.h"
int main() { return run(); }
```

#### 9, program `late_comparison`

`dep/late_comparison.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(T() == T())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace legacy { bool operator==(Any, Any); }
#endif
```

`late_comparison.cpp`:

```cpp
#include "dep/late_comparison.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late_comparison.h"
int main() { return run(); }
```

#### 9, program `late_template`

`dep/late_template.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace legacy { template <class U> int hit(U); }
#endif
```

`late_template.cpp`:

```cpp
#include "dep/late_template.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late_template.h"
int main() { return run(); }
```

#### 9, program `late_using_declaration`

`dep/late_using_declaration.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace more { int hit(Any); }
namespace legacy { using more::hit; }
#endif
```

`late_using_declaration.cpp`:

```cpp
#include "dep/late_using_declaration.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late_using_declaration.h"
int main() { return run(); }
```

<a id="t10"></a>

### 10. `failed_lookup::a_function_the_unit_declares_behind_the_use_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:157`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`, once with a second line `enumerate` and once without. `dep/` is read-only.
- Asserts: the program is judged twice. With the rule and a second line `enumerate`, the end is that of the table. With the rule alone it is `added 1, removed 2`: the new declaration in `acme` is not covered by the rule. The image is the unit with every `legacy` written `acme`; the header stays as it is.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `owned` | 7 / 7 | 7 / 9 | `derived_changed 1` |

#### 10, program `owned`

`dep/owned.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else

#endif
```

`owned.cpp`:

```cpp
#include "dep/owned.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/owned.h"
namespace acme { int hit(Any); }
int main() { return run(); }
```

<a id="t11"></a>

### 11. `failed_lookup::a_lookup_that_many_directives_lead_to_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:186`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only. A comment of the test says that g++ 13 does not link the `order` programs.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is. Every compiler changes the value of the first four; the two `…_empty` images are right.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `incomplete` | 7 / 50 | 7 / 50 | `derived_changed 1, derived_only_post 1, unaccounted effects/injected-friend 1` |
| `incomplete_order` | 7 / 50 | 7 / 50 | `derived_changed 1` |
| `complete` | 7 / 50 | 7 / 50 | `derived_changed 1, derived_only_post 1, unaccounted effects/injected-friend 1` |
| `complete_order` | 7 / 50 | 7 / 50 | `derived_changed 1` |
| `incomplete_empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `incomplete_order_empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |

#### 11, program `incomplete`

`dep/incomplete.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
namespace a17 { using namespace a18; using namespace b18; }
namespace b17 { using namespace a18; using namespace b18; }
namespace a16 { using namespace a17; using namespace b17; }
namespace b16 { using namespace a17; using namespace b17; }
namespace a15 { using namespace a16; using namespace b16; }
namespace b15 { using namespace a16; using namespace b16; }
namespace a14 { using namespace a15; using namespace b15; }
namespace b14 { using namespace a15; using namespace b15; }
namespace a13 { using namespace a14; using namespace b14; }
namespace b13 { using namespace a14; using namespace b14; }
namespace a12 { using namespace a13; using namespace b13; }
namespace b12 { using namespace a13; using namespace b13; }
namespace a11 { using namespace a12; using namespace b12; }
namespace b11 { using namespace a12; using namespace b12; }
namespace a10 { using namespace a11; using namespace b11; }
namespace b10 { using namespace a11; using namespace b11; }
namespace a9 { using namespace a10; using namespace b10; }
namespace b9 { using namespace a10; using namespace b10; }
namespace a8 { using namespace a9; using namespace b9; }
namespace b8 { using namespace a9; using namespace b9; }
namespace a7 { using namespace a8; using namespace b8; }
namespace b7 { using namespace a8; using namespace b8; }
namespace a6 { using namespace a7; using namespace b7; }
namespace b6 { using namespace a7; using namespace b7; }
namespace a5 { using namespace a6; using namespace b6; }
namespace b5 { using namespace a6; using namespace b6; }
namespace a4 { using namespace a5; using namespace b5; }
namespace b4 { using namespace a5; using namespace b5; }
namespace a3 { using namespace a4; using namespace b4; }
namespace b3 { using namespace a4; using namespace b4; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
extern "C" [[gnu::weak]] int probe();
template <class T> struct W { friend int probe() { return 1; } };
namespace acme { int hit(const W<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`incomplete.cpp`:

```cpp
#include "dep/incomplete.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int main() { int (*volatile p)() = probe; return p ? 50 : x; }
```

#### 11, program `incomplete_order`

`dep/incomplete_order.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
namespace a17 { using namespace a18; using namespace b18; }
namespace b17 { using namespace a18; using namespace b18; }
namespace a16 { using namespace a17; using namespace b17; }
namespace b16 { using namespace a17; using namespace b17; }
namespace a15 { using namespace a16; using namespace b16; }
namespace b15 { using namespace a16; using namespace b16; }
namespace a14 { using namespace a15; using namespace b15; }
namespace b14 { using namespace a15; using namespace b15; }
namespace a13 { using namespace a14; using namespace b14; }
namespace b13 { using namespace a14; using namespace b14; }
namespace a12 { using namespace a13; using namespace b13; }
namespace b12 { using namespace a13; using namespace b13; }
namespace a11 { using namespace a12; using namespace b12; }
namespace b11 { using namespace a12; using namespace b12; }
namespace a10 { using namespace a11; using namespace b11; }
namespace b10 { using namespace a11; using namespace b11; }
namespace a9 { using namespace a10; using namespace b10; }
namespace b9 { using namespace a10; using namespace b10; }
namespace a8 { using namespace a9; using namespace b9; }
namespace b8 { using namespace a9; using namespace b9; }
namespace a7 { using namespace a8; using namespace b8; }
namespace b7 { using namespace a8; using namespace b8; }
namespace a6 { using namespace a7; using namespace b7; }
namespace b6 { using namespace a7; using namespace b7; }
namespace a5 { using namespace a6; using namespace b6; }
namespace b5 { using namespace a6; using namespace b6; }
namespace a4 { using namespace a5; using namespace b5; }
namespace b4 { using namespace a5; using namespace b5; }
namespace a3 { using namespace a4; using namespace b4; }
namespace b3 { using namespace a4; using namespace b4; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section("tab")]] const int St<T>::v = sizeof(T) == 4 ? 50 : 7;
template <class T> struct W { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const W<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`incomplete_order.cpp`:

```cpp
#include "dep/incomplete_order.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
auto *b = &St<long>::v;
int size = sizeof(W<int>);
extern "C" const int __start_tab[];
int main() { return x == 7 ? __start_tab[0] : x; }
```

#### 11, program `complete`

`dep/complete.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a3 { using namespace z; } namespace b3 { using namespace z; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
extern "C" [[gnu::weak]] int probe();
template <class T> struct W { friend int probe() { return 1; } };
namespace acme { int hit(const W<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`complete.cpp`:

```cpp
#include "dep/complete.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int main() { int (*volatile p)() = probe; return p ? 50 : x; }
```

#### 11, program `complete_order`

`dep/complete_order.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a3 { using namespace z; } namespace b3 { using namespace z; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section("tab")]] const int St<T>::v = sizeof(T) == 4 ? 50 : 7;
template <class T> struct W { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const W<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`complete_order.cpp`:

```cpp
#include "dep/complete_order.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
auto *b = &St<long>::v;
int size = sizeof(W<int>);
extern "C" const int __start_tab[];
int main() { return x == 7 ? __start_tab[0] : x; }
```

#### 11, program `incomplete_empty`

`dep/incomplete_empty.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
namespace a17 { using namespace a18; using namespace b18; }
namespace b17 { using namespace a18; using namespace b18; }
namespace a16 { using namespace a17; using namespace b17; }
namespace b16 { using namespace a17; using namespace b17; }
namespace a15 { using namespace a16; using namespace b16; }
namespace b15 { using namespace a16; using namespace b16; }
namespace a14 { using namespace a15; using namespace b15; }
namespace b14 { using namespace a15; using namespace b15; }
namespace a13 { using namespace a14; using namespace b14; }
namespace b13 { using namespace a14; using namespace b14; }
namespace a12 { using namespace a13; using namespace b13; }
namespace b12 { using namespace a13; using namespace b13; }
namespace a11 { using namespace a12; using namespace b12; }
namespace b11 { using namespace a12; using namespace b12; }
namespace a10 { using namespace a11; using namespace b11; }
namespace b10 { using namespace a11; using namespace b11; }
namespace a9 { using namespace a10; using namespace b10; }
namespace b9 { using namespace a10; using namespace b10; }
namespace a8 { using namespace a9; using namespace b9; }
namespace b8 { using namespace a9; using namespace b9; }
namespace a7 { using namespace a8; using namespace b8; }
namespace b7 { using namespace a8; using namespace b8; }
namespace a6 { using namespace a7; using namespace b7; }
namespace b6 { using namespace a7; using namespace b7; }
namespace a5 { using namespace a6; using namespace b6; }
namespace b5 { using namespace a6; using namespace b6; }
namespace a4 { using namespace a5; using namespace b5; }
namespace b4 { using namespace a5; using namespace b5; }
namespace a3 { using namespace a4; using namespace b4; }
namespace b3 { using namespace a4; using namespace b4; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
extern "C" [[gnu::weak]] int probe();
template <class T> struct W { friend int probe() { return 1; } };
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`incomplete_empty.cpp`:

```cpp
#include "dep/incomplete_empty.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int main() { int (*volatile p)() = probe; return p ? 50 : x; }
```

#### 11, program `incomplete_order_empty`

`dep/incomplete_order_empty.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
namespace a17 { using namespace a18; using namespace b18; }
namespace b17 { using namespace a18; using namespace b18; }
namespace a16 { using namespace a17; using namespace b17; }
namespace b16 { using namespace a17; using namespace b17; }
namespace a15 { using namespace a16; using namespace b16; }
namespace b15 { using namespace a16; using namespace b16; }
namespace a14 { using namespace a15; using namespace b15; }
namespace b14 { using namespace a15; using namespace b15; }
namespace a13 { using namespace a14; using namespace b14; }
namespace b13 { using namespace a14; using namespace b14; }
namespace a12 { using namespace a13; using namespace b13; }
namespace b12 { using namespace a13; using namespace b13; }
namespace a11 { using namespace a12; using namespace b12; }
namespace b11 { using namespace a12; using namespace b12; }
namespace a10 { using namespace a11; using namespace b11; }
namespace b10 { using namespace a11; using namespace b11; }
namespace a9 { using namespace a10; using namespace b10; }
namespace b9 { using namespace a10; using namespace b10; }
namespace a8 { using namespace a9; using namespace b9; }
namespace b8 { using namespace a9; using namespace b9; }
namespace a7 { using namespace a8; using namespace b8; }
namespace b7 { using namespace a8; using namespace b8; }
namespace a6 { using namespace a7; using namespace b7; }
namespace b6 { using namespace a7; using namespace b7; }
namespace a5 { using namespace a6; using namespace b6; }
namespace b5 { using namespace a6; using namespace b6; }
namespace a4 { using namespace a5; using namespace b5; }
namespace b4 { using namespace a5; using namespace b5; }
namespace a3 { using namespace a4; using namespace b4; }
namespace b3 { using namespace a4; using namespace b4; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section("tab")]] const int St<T>::v = sizeof(T) == 4 ? 50 : 7;
template <class T> struct W { char c[&St<T>::v ? 1 : 2]; };
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`incomplete_order_empty.cpp`:

```cpp
#include "dep/incomplete_order_empty.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
auto *b = &St<long>::v;
int size = sizeof(W<int>);
extern "C" const int __start_tab[];
int main() { return x == 7 ? __start_tab[0] : x; }
```

<a id="t12"></a>

### 12. `failed_lookup::a_right_image_is_refused_if_a_dependency_opens_the_destination`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:242`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is. All 31 images are right: refusing them is a stated limit.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails. One of the 31 programs has another shape: `concept` (a concept with a requires-expression).

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `types` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `extern_c_types` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `nested_namespace` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `using_declaration_of_a_type` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `using_directive` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `hidden_friend` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `other_function` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `member_function` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `member_template` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `constructor_template` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `member_template_of_a_class_template` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `generic_lambda` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `deduction_guide` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `selected` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `argument` | 7 / 7 | 7 / 7 | `unaccounted substitution/unaccounted 1` |
| `another_namespace` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `completed_base` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `source_other_function` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `source_late` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `late_hidden_friend` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `late_empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `late_nested` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `late_directive` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `call_empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `call_both` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `call_candidate` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `compared_empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `compared_both` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `compared_candidate` | 7 / 7 | 7 / 7 | `derived_changed 1` |
| `concept` | 7 / 7 | 7 / 7 | `unaccounted substitution/row-unresolved 1` |

#### 12, program `empty`

`dep/empty.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`empty.cpp`:

```cpp
#include "dep/empty.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `types`

`dep/types.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { struct Q { }; enum class C { a }; using I = int; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`types.cpp`:

```cpp
#include "dep/types.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `extern_c_types`

`dep/extern_c_types.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { extern "C" { struct Q { int a; }; typedef int I; } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`extern_c_types.cpp`:

```cpp
#include "dep/extern_c_types.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `nested_namespace`

`dep/nested_namespace.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace detail { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`nested_namespace.cpp`:

```cpp
#include "dep/nested_namespace.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `using_declaration_of_a_type`

`dep/using_declaration_of_a_type.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
struct Q0 { };
namespace acme { using ::Q0; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`using_declaration_of_a_type.cpp`:

```cpp
#include "dep/using_declaration_of_a_type.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `using_directive`

`dep/using_directive.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace more { int hit(const K<int> &); }
namespace acme { using namespace more; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`using_directive.cpp`:

```cpp
#include "dep/using_directive.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `hidden_friend`

`dep/hidden_friend.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { struct H { friend int hit(const K<int> &) { return 1; } }; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`hidden_friend.cpp`:

```cpp
#include "dep/hidden_friend.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `other_function`

`dep/other_function.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int other(int); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`other_function.cpp`:

```cpp
#include "dep/other_function.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `member_function`

`dep/member_function.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { struct Y { int get(); }; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`member_function.cpp`:

```cpp
#include "dep/member_function.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `member_template`

`dep/member_template.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { struct Y { template <class U> int get(U); }; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`member_template.cpp`:

```cpp
#include "dep/member_template.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `constructor_template`

`dep/constructor_template.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { struct Y { template <class U> Y(const U &); }; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`constructor_template.cpp`:

```cpp
#include "dep/constructor_template.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `member_template_of_a_class_template`

`dep/member_template_of_a_class_template.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { template <class W> struct Y { template <class U> int get(U); }; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`member_template_of_a_class_template.cpp`:

```cpp
#include "dep/member_template_of_a_class_template.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `generic_lambda`

`dep/generic_lambda.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { inline auto y = [](auto u) { return u; }; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`generic_lambda.cpp`:

```cpp
#include "dep/generic_lambda.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `deduction_guide`

`dep/deduction_guide.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { template <class U> struct Y { Y(U, int); }; template <class U> Y(U) -> Y<U>; }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`deduction_guide.cpp`:

```cpp
#include "dep/deduction_guide.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `selected`

`dep/selected.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype((sink(T()), typename Box<T>::nope()))>::type> { static constexpr int v = 9; };
```

`selected.cpp`:

```cpp
#include "dep/selected.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `argument`

`dep/argument.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(miss(T()), hit(T())))>::type> { static constexpr int v = 9; };
```

`argument.cpp`:

```cpp
#include "dep/argument.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `another_namespace`

`dep/another_namespace.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace in { } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`another_namespace.cpp`:

```cpp
#include "dep/another_namespace.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `completed_base`

`dep/completed_base.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { namespace in { } }

#endif
```

`completed_base.cpp`:

```cpp
#include "dep/completed_base.h"
namespace legacy { namespace in { struct B { }; } struct E; }
extern legacy::E *e;
int run() { return f(e); }
#define SECOND
#include "dep/completed_base.h"
namespace legacy { struct E : in::B { }; }
legacy::E *e = nullptr;
int main() { return run(); }
```

#### 12, program `source_other_function`

`dep/source_other_function.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int other(int); }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`source_other_function.cpp`:

```cpp
#include "dep/source_other_function.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 12, program `source_late`

`dep/source_late.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace legacy { }
#endif
```

`source_late.cpp`:

```cpp
#include "dep/source_late.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/source_late.h"
int main() { return run(); }
```

#### 12, program `late_hidden_friend`

`dep/late_hidden_friend.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { struct H { friend int hit(Any) { return 1; } }; }
#endif
```

`late_hidden_friend.cpp`:

```cpp
#include "dep/late_hidden_friend.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late_hidden_friend.h"
int main() { return run(); }
```

#### 12, program `late_empty`

`dep/late_empty.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { }
#endif
```

`late_empty.cpp`:

```cpp
#include "dep/late_empty.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late_empty.h"
int main() { return run(); }
```

#### 12, program `late_nested`

`dep/late_nested.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { namespace v3 { int hit(Any); } }
#endif
```

`late_nested.cpp`:

```cpp
#include "dep/late_nested.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late_nested.h"
int main() { return run(); }
```

#### 12, program `late_directive`

`dep/late_directive.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace more { int hit(Any); }
namespace acme { using namespace more; }
#endif
```

`late_directive.cpp`:

```cpp
#include "dep/late_directive.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/late_directive.h"
int main() { return run(); }
```

#### 12, program `call_empty`

`dep/call_empty.h`:

```cpp
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`call_empty.cpp`:

```cpp
#include "dep/call_empty.h"
namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
```

#### 12, program `call_both`

`dep/call_both.h`:

```cpp
namespace legacy { }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`call_both.cpp`:

```cpp
#include "dep/call_both.h"
namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
```

#### 12, program `call_candidate`

`dep/call_candidate.h`:

```cpp
namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`call_candidate.cpp`:

```cpp
#include "dep/call_candidate.h"
namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
```

#### 12, program `compared_empty`

`dep/compared_empty.h`:

```cpp
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(T() == T())>::type> { static constexpr int v = 9; };
```

`compared_empty.cpp`:

```cpp
#include "dep/compared_empty.h"
namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
```

#### 12, program `compared_both`

`dep/compared_both.h`:

```cpp
namespace legacy { }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(T() == T())>::type> { static constexpr int v = 9; };
```

`compared_both.cpp`:

```cpp
#include "dep/compared_both.h"
namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
```

#### 12, program `compared_candidate`

`dep/compared_candidate.h`:

```cpp
namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(T() == T())>::type> { static constexpr int v = 9; };
```

`compared_candidate.cpp`:

```cpp
#include "dep/compared_candidate.h"
namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
```

#### 12, program `concept`

`dep/concept.h`:

```cpp
namespace acme { }
template <class T> concept C = requires (T t) { t == t; };
```

`concept.cpp`:

```cpp
#include "dep/concept.h"
namespace legacy { struct E { int v; }; }
constexpr int value = C<legacy::E> ? 9 : 7;
int main() { return value; }
```

<a id="t13"></a>

### 13. `failed_lookup::an_image_that_every_compiler_changes_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:227`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is. All six images are wrong with every compiler.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X<T, typename V<decltype(…)>::type>`: `type` stands behind a qualifier whose argument fails. Of the four `…_first` programs, `deduction_first` and `requires_first` have another shape in use: the lookup is in the trailing return type of a function template or in a requires-expression of a function body, and `X` is not used. `later_class_first` has a second detector, `Y<U, decltype(void(hit(U())))>`.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `ordinary_lookup_start` | 7 / 50 | 7 / 50 | `derived_only_post 1` |
| `source_start` | 50 / 7 | 50 / 7 | `derived_only_pre 1` |
| `deduction_first` | 7 / 9 | 7 / 9 | `derived_changed 2` |
| `requires_first` | 7 / 9 | 7 / 9 | `derived_changed 2` |
| `later_class_first` | 7 / 9 | 7 / 9 | `derived_changed 7` |
| `later_alias_first` | 7 / 9 | 7 / 9 | `derived_changed 7` |

#### 13, program `ordinary_lookup_start`

`dep/ordinary_lookup_start.h`:

```cpp
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = 50);
template <class T> struct KS { char c[&St<T>::v ? 1 : 2]; };
template <class T> struct Box { };
namespace acme { int hit(const KS<int> &); }
```

`ordinary_lookup_start.cpp`:

```cpp
#include "dep/ordinary_lookup_start.h"
struct G { int v; };
namespace legacy {
int hit(...);
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
}
constexpr int x = legacy::X<G>::v;
int main() { return x == 9 ? n : 1; }
```

#### 13, program `source_start`

`dep/source_start.h`:

```cpp
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = 50);
template <class T> struct KS { char c[&St<T>::v ? 1 : 2]; };
template <class T> struct Box { };
namespace legacy { int hit(const KS<int> &); }
int hit(...);
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype((hit(T()), typename Box<T>::nope()))>::type> { static constexpr int v = 9; };
```

`source_start.cpp`:

```cpp
#include "dep/source_start.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int main() { return x == 7 ? n : 1; }
```

#### 13, program `deduction_first`

`dep/deduction_first.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(Any); }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr auto g(T t, int) -> decltype(hit(t), 9) { return 9; }
template <class T> constexpr int g(T, long) { return 7; }
template <class T> constexpr int f(T t) { return g(t, 0); }
#else

#endif
```

`deduction_first.cpp`:

```cpp
#include "dep/deduction_first.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/deduction_first.h"
int main() { return run(); }
```

#### 13, program `requires_first`

`dep/requires_first.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(Any); }

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T t) { if constexpr (requires { hit(t); }) return 9; else return 7; }
#else

#endif
```

`requires_first.cpp`:

```cpp
#include "dep/requires_first.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/requires_first.h"
int main() { return run(); }
```

#### 13, program `later_class_first`

`dep/later_class_first.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(Any); }
template <class U, class Z = void> struct Y { };
template <class U> struct Y<U, decltype(void(hit(U())))> { using type = int; };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(typename Y<T>::type())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else

#endif
```

`later_class_first.cpp`:

```cpp
#include "dep/later_class_first.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/later_class_first.h"
int main() { return run(); }
```

#### 13, program `later_alias_first`

`dep/later_alias_first.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(Any); }
template <class U> using al = decltype(hit(U()));
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(al<T>())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else

#endif
```

`later_alias_first.cpp`:

```cpp
#include "dep/later_alias_first.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/later_alias_first.h"
int main() { return run(); }
```

<a id="t14"></a>

### 14. `failed_lookup::an_operator_of_the_destination_beside_a_built_in_one_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:179`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify gives each program the end in the table, a refusal, and the values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is. The reason counts the checks of the program. With g++ the images are wrong.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b), `X0<T, typename V<decltype(…), typename Box<T>::nope>::type>`; what fails is `Box<T>::nope`, behind the operand with the operator.

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `comparisons` | 7 / 7 | 7 / 50 | `derived_changed 6` |
| `scoped` | 7 / 7 | 7 / 50 | `derived_changed 3` |
| `plain` | 7 / 7 | 7 / 50 | `derived_changed 25` |

#### 14, program `comparisons`

`dep/comparisons.h`:

```cpp
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { bool operator==(const K<0> &, const K<0> &); bool operator!=(const K<1> &, const K<1> &); bool operator<(const K<2> &, const K<2> &); bool operator>(const K<3> &, const K<3> &); bool operator<=(const K<4> &, const K<4> &); bool operator>=(const K<5> &, const K<5> &); }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`comparisons.cpp`:

```cpp
#include "dep/comparisons.h"
namespace legacy { enum class E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{}));
constexpr int value = sum != 7 * 6 ? 1 : seen == 0 ? 7 : seen == 6 ? 50 : 2;
int main() { return value; }
```

#### 14, program `scoped`

`dep/scoped.h`:

```cpp
#include <compare>
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { bool operator,(const K<0> &, const K<0> &); bool operator<=>(const K<1> &, const K<1> &); bool operator&(const K<2> &); }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() , lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() <=> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(&lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`scoped.cpp`:

```cpp
#include "dep/scoped.h"
namespace legacy { enum class E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{}));
constexpr int value = sum != 7 * 3 ? 1 : seen == 0 ? 7 : seen == 3 ? 50 : 2;
int main() { return value; }
```

#### 14, program `plain`

`dep/plain.h`:

```cpp
#include <compare>
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
constexpr int flag(Tag<6>);
constexpr int flag(Tag<7>);
constexpr int flag(Tag<8>);
constexpr int flag(Tag<9>);
constexpr int flag(Tag<10>);
constexpr int flag(Tag<11>);
constexpr int flag(Tag<12>);
constexpr int flag(Tag<13>);
constexpr int flag(Tag<14>);
constexpr int flag(Tag<15>);
constexpr int flag(Tag<16>);
constexpr int flag(Tag<17>);
constexpr int flag(Tag<18>);
constexpr int flag(Tag<19>);
constexpr int flag(Tag<20>);
constexpr int flag(Tag<21>);
constexpr int flag(Tag<22>);
constexpr int flag(Tag<23>);
constexpr int flag(Tag<24>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { bool operator==(const K<0> &, const K<0> &); bool operator!=(const K<1> &, const K<1> &); bool operator<(const K<2> &, const K<2> &); bool operator>(const K<3> &, const K<3> &); bool operator<=(const K<4> &, const K<4> &); bool operator>=(const K<5> &, const K<5> &); bool operator,(const K<6> &, const K<6> &); bool operator<=>(const K<7> &, const K<7> &); bool operator&&(const K<8> &, const K<8> &); bool operator||(const K<9> &, const K<9> &); bool operator+(const K<10> &, const K<10> &); bool operator-(const K<11> &, const K<11> &); bool operator*(const K<12> &, const K<12> &); bool operator/(const K<13> &, const K<13> &); bool operator%(const K<14> &, const K<14> &); bool operator&(const K<15> &, const K<15> &); bool operator|(const K<16> &, const K<16> &); bool operator^(const K<17> &, const K<17> &); bool operator<<(const K<18> &, const K<18> &); bool operator>>(const K<19> &, const K<19> &); bool operator&(const K<20> &); bool operator!(const K<21> &); bool operator-(const K<22> &); bool operator+(const K<23> &); bool operator~(const K<24> &); }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X6 { static constexpr int v = 7; };
template <class T> struct X6<T, typename V<decltype(lv<T>() , lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X7 { static constexpr int v = 7; };
template <class T> struct X7<T, typename V<decltype(lv<T>() <=> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X8 { static constexpr int v = 7; };
template <class T> struct X8<T, typename V<decltype(lv<T>() && lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X9 { static constexpr int v = 7; };
template <class T> struct X9<T, typename V<decltype(lv<T>() || lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X10 { static constexpr int v = 7; };
template <class T> struct X10<T, typename V<decltype(lv<T>() + lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X11 { static constexpr int v = 7; };
template <class T> struct X11<T, typename V<decltype(lv<T>() - lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X12 { static constexpr int v = 7; };
template <class T> struct X12<T, typename V<decltype(lv<T>() * lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X13 { static constexpr int v = 7; };
template <class T> struct X13<T, typename V<decltype(lv<T>() / lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X14 { static constexpr int v = 7; };
template <class T> struct X14<T, typename V<decltype(lv<T>() % lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X15 { static constexpr int v = 7; };
template <class T> struct X15<T, typename V<decltype(lv<T>() & lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X16 { static constexpr int v = 7; };
template <class T> struct X16<T, typename V<decltype(lv<T>() | lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X17 { static constexpr int v = 7; };
template <class T> struct X17<T, typename V<decltype(lv<T>() ^ lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X18 { static constexpr int v = 7; };
template <class T> struct X18<T, typename V<decltype(lv<T>() << lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X19 { static constexpr int v = 7; };
template <class T> struct X19<T, typename V<decltype(lv<T>() >> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X20 { static constexpr int v = 7; };
template <class T> struct X20<T, typename V<decltype(&lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X21 { static constexpr int v = 7; };
template <class T> struct X21<T, typename V<decltype(!lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X22 { static constexpr int v = 7; };
template <class T> struct X22<T, typename V<decltype(-lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X23 { static constexpr int v = 7; };
template <class T> struct X23<T, typename V<decltype(+lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X24 { static constexpr int v = 7; };
template <class T> struct X24<T, typename V<decltype(~lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`plain.cpp`:

```cpp
#include "dep/plain.h"
namespace legacy { enum E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v + X6<legacy::E>::v + X7<legacy::E>::v + X8<legacy::E>::v + X9<legacy::E>::v + X10<legacy::E>::v + X11<legacy::E>::v + X12<legacy::E>::v + X13<legacy::E>::v + X14<legacy::E>::v + X15<legacy::E>::v + X16<legacy::E>::v + X17<legacy::E>::v + X18<legacy::E>::v + X19<legacy::E>::v + X20<legacy::E>::v + X21<legacy::E>::v + X22<legacy::E>::v + X23<legacy::E>::v + X24<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{})) + __builtin_constant_p(flag(Tag<6>{})) + __builtin_constant_p(flag(Tag<7>{})) + __builtin_constant_p(flag(Tag<8>{})) + __builtin_constant_p(flag(Tag<9>{})) + __builtin_constant_p(flag(Tag<10>{})) + __builtin_constant_p(flag(Tag<11>{})) + __builtin_constant_p(flag(Tag<12>{})) + __builtin_constant_p(flag(Tag<13>{})) + __builtin_constant_p(flag(Tag<14>{})) + __builtin_constant_p(flag(Tag<15>{})) + __builtin_constant_p(flag(Tag<16>{})) + __builtin_constant_p(flag(Tag<17>{})) + __builtin_constant_p(flag(Tag<18>{})) + __builtin_constant_p(flag(Tag<19>{})) + __builtin_constant_p(flag(Tag<20>{})) + __builtin_constant_p(flag(Tag<21>{})) + __builtin_constant_p(flag(Tag<22>{})) + __builtin_constant_p(flag(Tag<23>{})) + __builtin_constant_p(flag(Tag<24>{}));
constexpr int value = sum != 7 * 25 ? 1 : seen == 0 ? 7 : seen == 25 ? 50 : 2;
int main() { return value; }
```

<a id="t15"></a>

### 15. `failed_lookup::known_wrong_gcc_looks_a_name_up_where_clang_does_not`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:220`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: verify says `verified` for all 17, a stated wrong acceptance: the value changes with g++ only. The image is the unit with every `legacy` written `acme`; the header stays as it is.
- At the trial pin: "9 go from accepted to refused. Those 9 are of `known_wrong_gcc_looks_a_name_up_where_clang_does_not`: GCC changes their value, so the refusal is right (Kiln WP-5745, shown by the same two merges)." The work package does not name the nine here. The migration test of the same programs (`crates/slip_cli/tests/migrate_run/failed_lookup.rs`, constant `HELD`) lists nine that are held since WP-5745: `later_class`, `later_alias`, `alias`, `alias_and_call`, `class_default`, `return_type`, `array_bound`, `template_default`, `noexcept`. That they are the same nine is by reading.
- Shape: mixed. (b) `X<T, typename V<decltype(…)>::type>` in `source`, `source_late`, `other_class`, `later_class`, `later_alias`, `alias`, `alias_and_call`, `class_default` and `ordinary_lookup`. Another shape in the other eight: `deduction`, `return_type`, `array_bound`, `template_default`, `noexcept` and `explicit_deduction` (deduction of a function template), `requires` and `explicit_constraint` (a requires-expression in a function body).

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `source` | 7 / 7 | 50 / 7 | `verified` |
| `source_late` | 7 / 7 | 9 / 7 | `verified` |
| `other_class` | 7 / 7 | 7 / 9 | `verified` |
| `deduction` | 7 / 7 | 7 / 9 | `verified` |
| `requires` | 7 / 7 | 7 / 9 | `verified` |
| `later_class` | 7 / 7 | 7 / 9 | `verified` |
| `later_alias` | 7 / 7 | 7 / 9 | `verified` |
| `alias` | 7 / 7 | 7 / 50 | `verified` |
| `alias_and_call` | 7 / 7 | 7 / 50 | `verified` |
| `class_default` | 7 / 7 | 7 / 50 | `verified` |
| `return_type` | 7 / 7 | 7 / 50 | `verified` |
| `array_bound` | 7 / 7 | 7 / 50 | `verified` |
| `template_default` | 7 / 7 | 7 / 50 | `verified` |
| `noexcept` | 7 / 7 | 7 / 50 | `verified` |
| `explicit_constraint` | 7 / 7 | 7 / 50 | `verified` |
| `explicit_deduction` | 7 / 7 | 7 / 50 | `verified` |
| `ordinary_lookup` | 7 / 7 | 7 / 50 | `verified` |

#### 15, program `source`

`dep/source.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`source.cpp`:

```cpp
#include "dep/source.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `source_late`

`dep/source_late.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace legacy { int hit(Any); }
#endif
```

`source_late.cpp`:

```cpp
#include "dep/source_late.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/source_late.h"
int main() { return run(); }
```

#### 15, program `other_class`

`dep/other_class.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(Any); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else

#endif
```

`other_class.cpp`:

```cpp
#include "dep/other_class.h"
namespace legacy { struct B { }; }
namespace other { struct E; }
extern other::E *e;
int run() { return f(e); }
#define SECOND
#include "dep/other_class.h"
namespace other { struct E : legacy::B { }; }
other::E *e = nullptr;
int main() { return run(); }
```

#### 15, program `deduction`

`dep/deduction.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };


template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr auto g(T t, int) -> decltype(hit(t), 9) { return 9; }
template <class T> constexpr int g(T, long) { return 7; }
template <class T> constexpr int f(T t) { return g(t, 0); }
#else
namespace acme { int hit(Any); }
#endif
```

`deduction.cpp`:

```cpp
#include "dep/deduction.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/deduction.h"
int main() { return run(); }
```

#### 15, program `requires`

`dep/requires.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };


template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T t) { if constexpr (requires { hit(t); }) return 9; else return 7; }
#else
namespace acme { int hit(Any); }
#endif
```

`requires.cpp`:

```cpp
#include "dep/requires.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/requires.h"
int main() { return run(); }
```

#### 15, program `later_class`

`dep/later_class.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class U, class Z = void> struct Y { };
template <class U> struct Y<U, decltype(void(hit(U())))> { using type = int; };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(typename Y<T>::type())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`later_class.cpp`:

```cpp
#include "dep/later_class.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/later_class.h"
int main() { return run(); }
```

#### 15, program `later_alias`

`dep/later_alias.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class U> using al = decltype(hit(U()));
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(al<T>())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`later_alias.cpp`:

```cpp
#include "dep/later_alias.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/later_alias.h"
int main() { return run(); }
```

#### 15, program `alias`

`dep/alias.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class U> using al = decltype(miss(U()));
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(al<T>() + hit(T()))>::type> { static constexpr int v = 9; };
```

`alias.cpp`:

```cpp
#include "dep/alias.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `alias_and_call`

`dep/alias_and_call.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class U> using al = decltype(miss(U()));
template <class U> auto wrap(U u) -> decltype(hit(u));
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(al<T>() + wrap(T()))>::type> { static constexpr int v = 9; };
```

`alias_and_call.cpp`:

```cpp
#include "dep/alias_and_call.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `class_default`

`dep/class_default.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class U, class Z = decltype(miss(U()))> struct D { using type = int; };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype((typename D<T>::type(), hit(T())))>::type> { static constexpr int v = 9; };
```

`class_default.cpp`:

```cpp
#include "dep/class_default.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `return_type`

`dep/return_type.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> auto g(T) -> decltype(miss(T()) + hit(T()));
template <class T> constexpr char (&h(int, decltype(g(T())) * = 0))[9];
template <class T> constexpr char (&h(...))[7];
template <class T> struct X { static constexpr int v = sizeof(h<T>(0)); };
```

`return_type.cpp`:

```cpp
#include "dep/return_type.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `array_bound`

`dep/array_bound.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> constexpr auto h(int) -> char (&)[sizeof(miss(T()) + hit(T())) + 9];
template <class T> constexpr char (&h(...))[7];
template <class T> struct X { static constexpr int v = sizeof(h<T>(0)); };
```

`array_bound.cpp`:

```cpp
#include "dep/array_bound.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `template_default`

`dep/template_default.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = decltype(miss(T()) + hit(T()))> constexpr char (&h(int))[9];
template <class T> constexpr char (&h(...))[7];
template <class T> struct X { static constexpr int v = sizeof(h<T>(0)); };
```

`template_default.cpp`:

```cpp
#include "dep/template_default.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `noexcept`

`dep/noexcept.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> constexpr char (&h(int, char (*)[noexcept(miss(T()) + hit(T())) + 1] = 0))[9];
template <class T> constexpr char (&h(...))[7];
template <class T> struct X { static constexpr int v = sizeof(h<T>(0)); };
```

`noexcept.cpp`:

```cpp
#include "dep/noexcept.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 15, program `explicit_constraint`

`dep/explicit_constraint.h`:

```cpp
struct X { explicit constexpr X() { } };
struct Y { constexpr Y() { } };
namespace acme { constexpr int k(X, int) { return 9; } }
```

`explicit_constraint.cpp`:

```cpp
#include "dep/explicit_constraint.h"
namespace legacy {
constexpr int k(Y, int) { return 7; }
template <class T> constexpr int g(T x) { if constexpr (requires { k({}, x); }) return 7; else return 50; }
}
int main() { return legacy::g(0); }
```

#### 15, program `explicit_deduction`

`dep/explicit_deduction.h`:

```cpp
struct X { explicit constexpr X() { } };
struct Y { constexpr Y() { } };
namespace acme { constexpr int k(X, int) { return 9; } }
```

`explicit_deduction.cpp`:

```cpp
#include "dep/explicit_deduction.h"
namespace legacy {
constexpr int k(Y, int) { return 7; }
template <class T> constexpr auto h(T x, int) -> decltype(k({}, x)) { return 7; }
template <class T> constexpr int h(T, long) { return 50; }
template <class T> constexpr int g(T x) { return h(x, 0); }
}
int main() { return legacy::g(0); }
```

#### 15, program `ordinary_lookup`

`dep/ordinary_lookup.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
```

`ordinary_lookup.cpp`:

```cpp
#include "dep/ordinary_lookup.h"
struct G { int v; };
namespace legacy {
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
}
constexpr int x = legacy::X<G>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

<a id="t16"></a>

### 16. `failed_lookup::one_program_of_each_family_ends_the_same_at_the_other_standards`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:290`.
- Facts: C++17 and C++23, one run each. The database names `clang++`, with no compatibility level. Rule: two lines, `relocate legacy => :: acme` and `relocate legacy2 => :: acme2`. `dep/` is read-only. Each program is the one of the same name in the family named by the first word; the texts are given again.
- Asserts: verify gives each program the same end at C++17 and at C++23, and the values are those of the table. The image is the unit with every `legacy` written `acme` (`legacy2` becomes `acme2`).
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b) in all but `known_deduction` (deduction of a function template).

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `use_function` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `way_template` | 7 / 7 | 7 / 9 | `derived_changed 1` |
| `operand_sum` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `operator_comparisons` | 7 / 7 | 7 / 50 | `derived_changed 6` |
| `empty_operator_comparisons` | 7 / 7 | 7 / 7 | `derived_changed 6` |
| `routes_incomplete_order` | 7 / 50 | 7 / 50 | `derived_changed 1` |
| `another_nested_type` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `second_both_opened` | 7 / 7 | 7 / 50 | `derived_changed 1` |
| `second_second_opened` | 7 / 7 | 7 / 50 | `verified` |
| `source_sum` | 7 / 7 | 50 / 7 | `derived_changed 1` |
| `known_source` | 7 / 7 | 50 / 7 | `verified` |
| `known_deduction` | 7 / 7 | 7 / 9 | `verified` |
| `right_empty` | 7 / 7 | 7 / 7 | `derived_changed 1` |

#### 16, program `use_function`

`dep/use_function.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
```

`use_function.cpp`:

```cpp
#include "dep/use_function.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/use_function.h"
int main() { return run(); }
```

#### 16, program `way_template`

`dep/way_template.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { template <class T> int hit(T); }
#endif
```

`way_template.cpp`:

```cpp
#include "dep/way_template.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/way_template.h"
int main() { return run(); }
```

#### 16, program `operand_sum`

`dep/operand_sum.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`operand_sum.cpp`:

```cpp
#include "dep/operand_sum.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 16, program `operator_comparisons`

`dep/operator_comparisons.h`:

```cpp
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { bool operator==(const K<0> &, const K<0> &); bool operator!=(const K<1> &, const K<1> &); bool operator<(const K<2> &, const K<2> &); bool operator>(const K<3> &, const K<3> &); bool operator<=(const K<4> &, const K<4> &); bool operator>=(const K<5> &, const K<5> &); }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`operator_comparisons.cpp`:

```cpp
#include "dep/operator_comparisons.h"
namespace legacy { enum class E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{}));
constexpr int value = sum != 7 * 6 ? 1 : seen == 0 ? 7 : seen == 6 ? 50 : 2;
int main() { return value; }
```

#### 16, program `empty_operator_comparisons`

`dep/empty_operator_comparisons.h`:

```cpp
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`empty_operator_comparisons.cpp`:

```cpp
#include "dep/empty_operator_comparisons.h"
namespace legacy { enum class E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{}));
constexpr int value = sum != 7 * 6 ? 1 : seen == 0 ? 7 : seen == 6 ? 50 : 2;
int main() { return value; }
```

#### 16, program `routes_incomplete_order`

`dep/routes_incomplete_order.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
namespace a17 { using namespace a18; using namespace b18; }
namespace b17 { using namespace a18; using namespace b18; }
namespace a16 { using namespace a17; using namespace b17; }
namespace b16 { using namespace a17; using namespace b17; }
namespace a15 { using namespace a16; using namespace b16; }
namespace b15 { using namespace a16; using namespace b16; }
namespace a14 { using namespace a15; using namespace b15; }
namespace b14 { using namespace a15; using namespace b15; }
namespace a13 { using namespace a14; using namespace b14; }
namespace b13 { using namespace a14; using namespace b14; }
namespace a12 { using namespace a13; using namespace b13; }
namespace b12 { using namespace a13; using namespace b13; }
namespace a11 { using namespace a12; using namespace b12; }
namespace b11 { using namespace a12; using namespace b12; }
namespace a10 { using namespace a11; using namespace b11; }
namespace b10 { using namespace a11; using namespace b11; }
namespace a9 { using namespace a10; using namespace b10; }
namespace b9 { using namespace a10; using namespace b10; }
namespace a8 { using namespace a9; using namespace b9; }
namespace b8 { using namespace a9; using namespace b9; }
namespace a7 { using namespace a8; using namespace b8; }
namespace b7 { using namespace a8; using namespace b8; }
namespace a6 { using namespace a7; using namespace b7; }
namespace b6 { using namespace a7; using namespace b7; }
namespace a5 { using namespace a6; using namespace b6; }
namespace b5 { using namespace a6; using namespace b6; }
namespace a4 { using namespace a5; using namespace b5; }
namespace b4 { using namespace a5; using namespace b5; }
namespace a3 { using namespace a4; using namespace b4; }
namespace b3 { using namespace a4; using namespace b4; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section("tab")]] const int St<T>::v = sizeof(T) == 4 ? 50 : 7;
template <class T> struct W { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const W<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`routes_incomplete_order.cpp`:

```cpp
#include "dep/routes_incomplete_order.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
auto *b = &St<long>::v;
int size = sizeof(W<int>);
extern "C" const int __start_tab[];
int main() { return x == 7 ? __start_tab[0] : x; }
```

#### 16, program `another_nested_type`

`dep/another_nested_type.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { namespace in { int hit(const K<int> &); } }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`another_nested_type.cpp`:

```cpp
#include "dep/another_nested_type.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 16, program `second_both_opened`

`dep/second_both_opened.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
namespace acme2 { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`second_both_opened.cpp`:

```cpp
#include "dep/second_both_opened.h"
namespace legacy2 { struct F { }; }
namespace legacy { struct E { int v; using Q = legacy2::F; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 16, program `second_second_opened`

`dep/second_second_opened.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme2 { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`second_second_opened.cpp`:

```cpp
#include "dep/second_second_opened.h"
namespace legacy2 { struct F { }; }
namespace legacy { struct E { int v; using Q = legacy2::F; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 16, program `source_sum`

`dep/source_sum.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`source_sum.cpp`:

```cpp
#include "dep/source_sum.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 16, program `known_source`

`dep/known_source.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`known_source.cpp`:

```cpp
#include "dep/known_source.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 16, program `known_deduction`

`dep/known_deduction.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };


template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr auto g(T t, int) -> decltype(hit(t), 9) { return 9; }
template <class T> constexpr int g(T, long) { return 7; }
template <class T> constexpr int f(T t) { return g(t, 0); }
#else
namespace acme { int hit(Any); }
#endif
```

`known_deduction.cpp`:

```cpp
#include "dep/known_deduction.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/known_deduction.h"
int main() { return run(); }
```

#### 16, program `right_empty`

`dep/right_empty.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`right_empty.cpp`:

```cpp
#include "dep/right_empty.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

<a id="t17"></a>

### 17. `failed_lookup::the_same_programs_are_accepted_if_nothing_else_opens_the_destination`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/failed_lookup.rs:258`.
- Facts: C++20 (`-std=c++20`). The database names `clang++`, with no compatibility level. Rule: `relocate legacy => :: acme`. `dep/` is read-only.
- Asserts: each program is one of the families above without the lines of its header that name `acme`. verify accepts it, `verified` or `by outcome` as in the table; only `operand_concept` stays refused, for its undeclared name. The values are those of the table. The image is the unit with every `legacy` written `acme`; the header stays as it is.
- At the trial pin: "These tests show it and are not turned:" (among them "15 tests of `failed_lookup`"). No end is given per program; see the quoted counts at the head of the group.
- Shape: (b) in all but `operand_concept` (a concept used in a class template).

| Program | clang++ 19, before / after | g++ 14, before / after | What verify must say |
|---|---|---|---|
| `use_function` | 7 / 7 | 7 / 7 | `verified` |
| `use_destructor` | 7 / 7 | 7 / 7 | `verified` |
| `way_friend_of_a_template` | 7 / 7 | 7 / 7 | `verified` |
| `operand_sum` | 7 / 7 | 7 / 7 | `verified` |
| `operand_argument_after_alias` | 7 / 7 | 7 / 7 | `by outcome` |
| `operand_argument` | 7 / 7 | 7 / 7 | `by outcome` |
| `operand_concept` | 7 / 7 | 7 / 7 | `unaccounted substitution/row-unresolved 1` |
| `operator_comparisons` | 7 / 7 | 7 / 7 | `verified` |
| `operator_plain` | 7 / 7 | 7 / 7 | `verified` |
| `routes_incomplete` | 7 / 7 | 7 / 7 | `verified` |
| `routes_incomplete_order` | 7 / 7 | 7 / 7 | `verified` |
| `another_nested_type` | 7 / 7 | 7 / 7 | `verified` |
| `another_member_argument` | 7 / 7 | 7 / 7 | `by outcome` |
| `another_completed_base` | 7 / 7 | 7 / 7 | `verified` |
| `source_sum` | 7 / 7 | 50 / 7 | `verified` |
| `source_late` | 7 / 7 | 9 / 7 | `verified` |
| `right_empty` | 7 / 7 | 7 / 7 | `verified` |
| `right_member_template` | 7 / 7 | 7 / 7 | `verified` |
| `right_another_namespace` | 7 / 7 | 7 / 7 | `verified` |
| `right_call_empty` | 7 / 7 | 7 / 7 | `verified` |

#### 17, program `use_function`

`dep/use_function.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
#endif
```

`use_function.cpp`:

```cpp
#include "dep/use_function.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/use_function.h"
int main() { return run(); }
```

#### 17, program `use_destructor`

`dep/use_destructor.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> struct S { int *p; constexpr S(int *q) : p(q) { } ~S() { *p = X<T>::v; } };
#else
#endif
```

`use_destructor.cpp`:

```cpp
#include "dep/use_destructor.h"
namespace legacy { struct E { int v; }; }
int run() { return [] { int r = 0; { S<legacy::E> s(&r); } return r; }(); }
#define SECOND
#include "dep/use_destructor.h"
int main() { return run(); }
```

#### 17, program `way_friend_of_a_template`

`dep/way_friend_of_a_template.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
#endif
```

`way_friend_of_a_template.cpp`:

```cpp
#include "dep/way_friend_of_a_template.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/way_friend_of_a_template.h"
int main() { return run(); }
```

#### 17, program `operand_sum`

`dep/operand_sum.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`operand_sum.cpp`:

```cpp
#include "dep/operand_sum.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `operand_argument_after_alias`

`dep/operand_argument_after_alias.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class U> using al = decltype(miss(U()));
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(al<T>(), hit(T())))>::type> { static constexpr int v = 9; };
```

`operand_argument_after_alias.cpp`:

```cpp
#include "dep/operand_argument_after_alias.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `operand_argument`

`dep/operand_argument.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(miss(T()), hit(T())))>::type> { static constexpr int v = 9; };
```

`operand_argument.cpp`:

```cpp
#include "dep/operand_argument.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `operand_concept`

`dep/operand_concept.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T> concept A = requires { miss(T()) + hit(T()); };
template <class T> struct X { static constexpr int v = A<T> ? 9 : 7; };
```

`operand_concept.cpp`:

```cpp
#include "dep/operand_concept.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `operator_comparisons`

`dep/operator_comparisons.h`:

```cpp
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`operator_comparisons.cpp`:

```cpp
#include "dep/operator_comparisons.h"
namespace legacy { enum class E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{}));
constexpr int value = sum != 7 * 6 ? 1 : seen == 0 ? 7 : seen == 6 ? 50 : 2;
int main() { return value; }
```

#### 17, program `operator_plain`

`dep/operator_plain.h`:

```cpp
#include <compare>
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
constexpr int flag(Tag<1>);
constexpr int flag(Tag<2>);
constexpr int flag(Tag<3>);
constexpr int flag(Tag<4>);
constexpr int flag(Tag<5>);
constexpr int flag(Tag<6>);
constexpr int flag(Tag<7>);
constexpr int flag(Tag<8>);
constexpr int flag(Tag<9>);
constexpr int flag(Tag<10>);
constexpr int flag(Tag<11>);
constexpr int flag(Tag<12>);
constexpr int flag(Tag<13>);
constexpr int flag(Tag<14>);
constexpr int flag(Tag<15>);
constexpr int flag(Tag<16>);
constexpr int flag(Tag<17>);
constexpr int flag(Tag<18>);
constexpr int flag(Tag<19>);
constexpr int flag(Tag<20>);
constexpr int flag(Tag<21>);
constexpr int flag(Tag<22>);
constexpr int flag(Tag<23>);
constexpr int flag(Tag<24>);
template <int N> struct K { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() == lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X1 { static constexpr int v = 7; };
template <class T> struct X1<T, typename V<decltype(lv<T>() != lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X2 { static constexpr int v = 7; };
template <class T> struct X2<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X3 { static constexpr int v = 7; };
template <class T> struct X3<T, typename V<decltype(lv<T>() > lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X4 { static constexpr int v = 7; };
template <class T> struct X4<T, typename V<decltype(lv<T>() <= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X5 { static constexpr int v = 7; };
template <class T> struct X5<T, typename V<decltype(lv<T>() >= lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X6 { static constexpr int v = 7; };
template <class T> struct X6<T, typename V<decltype(lv<T>() , lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X7 { static constexpr int v = 7; };
template <class T> struct X7<T, typename V<decltype(lv<T>() <=> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X8 { static constexpr int v = 7; };
template <class T> struct X8<T, typename V<decltype(lv<T>() && lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X9 { static constexpr int v = 7; };
template <class T> struct X9<T, typename V<decltype(lv<T>() || lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X10 { static constexpr int v = 7; };
template <class T> struct X10<T, typename V<decltype(lv<T>() + lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X11 { static constexpr int v = 7; };
template <class T> struct X11<T, typename V<decltype(lv<T>() - lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X12 { static constexpr int v = 7; };
template <class T> struct X12<T, typename V<decltype(lv<T>() * lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X13 { static constexpr int v = 7; };
template <class T> struct X13<T, typename V<decltype(lv<T>() / lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X14 { static constexpr int v = 7; };
template <class T> struct X14<T, typename V<decltype(lv<T>() % lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X15 { static constexpr int v = 7; };
template <class T> struct X15<T, typename V<decltype(lv<T>() & lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X16 { static constexpr int v = 7; };
template <class T> struct X16<T, typename V<decltype(lv<T>() | lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X17 { static constexpr int v = 7; };
template <class T> struct X17<T, typename V<decltype(lv<T>() ^ lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X18 { static constexpr int v = 7; };
template <class T> struct X18<T, typename V<decltype(lv<T>() << lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X19 { static constexpr int v = 7; };
template <class T> struct X19<T, typename V<decltype(lv<T>() >> lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X20 { static constexpr int v = 7; };
template <class T> struct X20<T, typename V<decltype(&lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X21 { static constexpr int v = 7; };
template <class T> struct X21<T, typename V<decltype(!lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X22 { static constexpr int v = 7; };
template <class T> struct X22<T, typename V<decltype(-lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X23 { static constexpr int v = 7; };
template <class T> struct X23<T, typename V<decltype(+lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
template <class T, class U = void> struct X24 { static constexpr int v = 7; };
template <class T> struct X24<T, typename V<decltype(~lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
```

`operator_plain.cpp`:

```cpp
#include "dep/operator_plain.h"
namespace legacy { enum E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v + X1<legacy::E>::v + X2<legacy::E>::v + X3<legacy::E>::v + X4<legacy::E>::v + X5<legacy::E>::v + X6<legacy::E>::v + X7<legacy::E>::v + X8<legacy::E>::v + X9<legacy::E>::v + X10<legacy::E>::v + X11<legacy::E>::v + X12<legacy::E>::v + X13<legacy::E>::v + X14<legacy::E>::v + X15<legacy::E>::v + X16<legacy::E>::v + X17<legacy::E>::v + X18<legacy::E>::v + X19<legacy::E>::v + X20<legacy::E>::v + X21<legacy::E>::v + X22<legacy::E>::v + X23<legacy::E>::v + X24<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{})) + __builtin_constant_p(flag(Tag<1>{})) + __builtin_constant_p(flag(Tag<2>{})) + __builtin_constant_p(flag(Tag<3>{})) + __builtin_constant_p(flag(Tag<4>{})) + __builtin_constant_p(flag(Tag<5>{})) + __builtin_constant_p(flag(Tag<6>{})) + __builtin_constant_p(flag(Tag<7>{})) + __builtin_constant_p(flag(Tag<8>{})) + __builtin_constant_p(flag(Tag<9>{})) + __builtin_constant_p(flag(Tag<10>{})) + __builtin_constant_p(flag(Tag<11>{})) + __builtin_constant_p(flag(Tag<12>{})) + __builtin_constant_p(flag(Tag<13>{})) + __builtin_constant_p(flag(Tag<14>{})) + __builtin_constant_p(flag(Tag<15>{})) + __builtin_constant_p(flag(Tag<16>{})) + __builtin_constant_p(flag(Tag<17>{})) + __builtin_constant_p(flag(Tag<18>{})) + __builtin_constant_p(flag(Tag<19>{})) + __builtin_constant_p(flag(Tag<20>{})) + __builtin_constant_p(flag(Tag<21>{})) + __builtin_constant_p(flag(Tag<22>{})) + __builtin_constant_p(flag(Tag<23>{})) + __builtin_constant_p(flag(Tag<24>{}));
constexpr int value = sum != 7 * 25 ? 1 : seen == 0 ? 7 : seen == 25 ? 50 : 2;
int main() { return value; }
```

#### 17, program `routes_incomplete`

`dep/routes_incomplete.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
namespace a17 { using namespace a18; using namespace b18; }
namespace b17 { using namespace a18; using namespace b18; }
namespace a16 { using namespace a17; using namespace b17; }
namespace b16 { using namespace a17; using namespace b17; }
namespace a15 { using namespace a16; using namespace b16; }
namespace b15 { using namespace a16; using namespace b16; }
namespace a14 { using namespace a15; using namespace b15; }
namespace b14 { using namespace a15; using namespace b15; }
namespace a13 { using namespace a14; using namespace b14; }
namespace b13 { using namespace a14; using namespace b14; }
namespace a12 { using namespace a13; using namespace b13; }
namespace b12 { using namespace a13; using namespace b13; }
namespace a11 { using namespace a12; using namespace b12; }
namespace b11 { using namespace a12; using namespace b12; }
namespace a10 { using namespace a11; using namespace b11; }
namespace b10 { using namespace a11; using namespace b11; }
namespace a9 { using namespace a10; using namespace b10; }
namespace b9 { using namespace a10; using namespace b10; }
namespace a8 { using namespace a9; using namespace b9; }
namespace b8 { using namespace a9; using namespace b9; }
namespace a7 { using namespace a8; using namespace b8; }
namespace b7 { using namespace a8; using namespace b8; }
namespace a6 { using namespace a7; using namespace b7; }
namespace b6 { using namespace a7; using namespace b7; }
namespace a5 { using namespace a6; using namespace b6; }
namespace b5 { using namespace a6; using namespace b6; }
namespace a4 { using namespace a5; using namespace b5; }
namespace b4 { using namespace a5; using namespace b5; }
namespace a3 { using namespace a4; using namespace b4; }
namespace b3 { using namespace a4; using namespace b4; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
extern "C" [[gnu::weak]] int probe();
template <class T> struct W { friend int probe() { return 1; } };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`routes_incomplete.cpp`:

```cpp
#include "dep/routes_incomplete.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int main() { int (*volatile p)() = probe; return p ? 50 : x; }
```

#### 17, program `routes_incomplete_order`

`dep/routes_incomplete_order.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
namespace a17 { using namespace a18; using namespace b18; }
namespace b17 { using namespace a18; using namespace b18; }
namespace a16 { using namespace a17; using namespace b17; }
namespace b16 { using namespace a17; using namespace b17; }
namespace a15 { using namespace a16; using namespace b16; }
namespace b15 { using namespace a16; using namespace b16; }
namespace a14 { using namespace a15; using namespace b15; }
namespace b14 { using namespace a15; using namespace b15; }
namespace a13 { using namespace a14; using namespace b14; }
namespace b13 { using namespace a14; using namespace b14; }
namespace a12 { using namespace a13; using namespace b13; }
namespace b12 { using namespace a13; using namespace b13; }
namespace a11 { using namespace a12; using namespace b12; }
namespace b11 { using namespace a12; using namespace b12; }
namespace a10 { using namespace a11; using namespace b11; }
namespace b10 { using namespace a11; using namespace b11; }
namespace a9 { using namespace a10; using namespace b10; }
namespace b9 { using namespace a10; using namespace b10; }
namespace a8 { using namespace a9; using namespace b9; }
namespace b8 { using namespace a9; using namespace b9; }
namespace a7 { using namespace a8; using namespace b8; }
namespace b7 { using namespace a8; using namespace b8; }
namespace a6 { using namespace a7; using namespace b7; }
namespace b6 { using namespace a7; using namespace b7; }
namespace a5 { using namespace a6; using namespace b6; }
namespace b5 { using namespace a6; using namespace b6; }
namespace a4 { using namespace a5; using namespace b5; }
namespace b4 { using namespace a5; using namespace b5; }
namespace a3 { using namespace a4; using namespace b4; }
namespace b3 { using namespace a4; using namespace b4; }
namespace a2 { using namespace a3; using namespace b3; }
namespace b2 { using namespace a3; using namespace b3; }
namespace a1 { using namespace a2; using namespace b2; }
namespace b1 { using namespace a2; using namespace b2; }
namespace a0 { using namespace a1; using namespace b1; }
namespace b0 { using namespace a1; using namespace b1; }
using namespace a0; using namespace b0;
template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section("tab")]] const int St<T>::v = sizeof(T) == 4 ? 50 : 7;
template <class T> struct W { char c[&St<T>::v ? 1 : 2]; };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`routes_incomplete_order.cpp`:

```cpp
#include "dep/routes_incomplete_order.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
auto *b = &St<long>::v;
int size = sizeof(W<int>);
extern "C" const int __start_tab[];
int main() { return x == 7 ? __start_tab[0] : x; }
```

#### 17, program `another_nested_type`

`dep/another_nested_type.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`another_nested_type.cpp`:

```cpp
#include "dep/another_nested_type.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `another_member_argument`

`dep/another_member_argument.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(sink(miss(T()), hit(T().q)))>::type> { static constexpr int v = 9; };
```

`another_member_argument.cpp`:

```cpp
#include "dep/another_member_argument.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `another_completed_base`

`dep/another_completed_base.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
#endif
```

`another_completed_base.cpp`:

```cpp
#include "dep/another_completed_base.h"
namespace legacy { namespace in { struct B { }; } struct E; }
extern legacy::E *e;
int run() { return f(e); }
#define SECOND
#include "dep/another_completed_base.h"
namespace legacy { struct E : in::B { }; }
legacy::E *e = nullptr;
int main() { return run(); }
```

#### 17, program `source_sum`

`dep/source_sum.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace legacy { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`source_sum.cpp`:

```cpp
#include "dep/source_sum.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `source_late`

`dep/source_late.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace legacy { int hit(Any); }
#endif
```

`source_late.cpp`:

```cpp
#include "dep/source_late.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/source_late.h"
int main() { return run(); }
```

#### 17, program `right_empty`

`dep/right_empty.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`right_empty.cpp`:

```cpp
#include "dep/right_empty.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `right_member_template`

`dep/right_member_template.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(T()))>::type> { static constexpr int v = 9; };
```

`right_member_template.cpp`:

```cpp
#include "dep/right_member_template.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `right_another_namespace`

`dep/right_another_namespace.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(miss(T()) + hit(typename T::Q()))>::type> { static constexpr int v = 9; };
```

`right_another_namespace.cpp`:

```cpp
#include "dep/right_another_namespace.h"
namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

#### 17, program `right_call_empty`

`dep/right_call_empty.h`:

```cpp
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
```

`right_call_empty.cpp`:

```cpp
#include "dep/right_call_empty.h"
namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
```

<a id="t18"></a>

### 18. `wp318_verify_compares_complete_failed_matches`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify.rs:4217`.
- Facts: C++20, the database names `clang++` with no level. Rule: `relocate legacy => :: acme`. One file, nothing read-only. The source is `tests/common/wp318_failed_lookup.cpp`.
- Forms: before; the right image, in which `namespace legacy` is written `namespace acme`; the wrong image "rebound", the right one with `struct X : A` written `struct X : B`.
- Asserts: the right image is `verified` with no finding. The rebound one is `not_verified` with two findings: `changed legacy::X`, and `derived_changed` for the match of `legacy::Select<type-parameter-0-0, void, void>` for `<legacy::X, void, void>`.
- At the trial pin: "`wp318_…` goes from verified to accepted by outcome;"
- Shape: (b), by reading: `missing` behind `typename T::first`, in a class template. A second argument, `Void<typename T::last>`, stands behind the failed one. `red-expected.md` does not say which of the two places it is.

`m.cpp (before)`:

```cpp
namespace legacy {
template<class...> using Void = void;
struct First {};
struct Second {};
struct A { using first = First; };
struct B { using first = Second; };
struct X : A { using last = long; };
template<class T, class, class> struct Select { static constexpr bool value = false; };
template<class T> struct Select<T, Void<typename T::first::missing>, Void<typename T::last>> {
  static constexpr bool value = true;
};
bool use() { return Select<X, void, void>::value; }
}
```

<a id="t19"></a>

### 19. `wp291_member_pointer::wp291_wp4282_variable_partial_member_pointer_is_refused`

- Crate `slip_cli`, test binary `verify`; defined at `crates/slip_cli/tests/verify/wp291_member_pointer.rs:104`.
- Facts: C++20, the database names `clang++` with `-I. -Idep` and no level. Rule of the wrong image: `relocate n::S::X => n::S :: h`. Rule of the control: `relocate n => :: m`. One file, nothing read-only.
- Forms: before; the wrong image, in which only the declaration `struct X {}` is written `struct h {}`; the control, a right image with namespace `n` written `m`.
- Asserts: clang++ finds `b` true before and false in the wrong image. verify says `not_verified`, and none of the findings is undecided. There are exactly four, all `derived_changed`: `b::<value>`; the match of `v<type-parameter-0-0, decltype(void(sizeof(int T::X::*)))>` for `<n::S, void>`; `v<n::S, void>::<definition>`; `v<n::S, void>::<value>`. The control is `verified` with no finding.
- At the trial pin: "the other three stay refused with an undecided row in place of a changed one." (this test is one of the three).
- Shape: (a), by reading: a partial specialization of the variable template `v` with `T` in front of the failure `T::X`. `red-expected.md` does not say which of the two places it is.

`main.cpp (before)`:

```cpp
namespace n { struct S { struct X {}; }; }
template<class T, class U> constexpr bool v = false;
template<class T> constexpr bool v<T, decltype(void(sizeof(int T::X::*)))> = true;
constexpr bool b = v<n::S, void>;
```

`main.cpp (wrong image)`:

```cpp
namespace n { struct S { struct h {}; }; }
template<class T, class U> constexpr bool v = false;
template<class T> constexpr bool v<T, decltype(void(sizeof(int T::X::*)))> = true;
constexpr bool b = v<n::S, void>;
```

`main.cpp (control)`:

```cpp
namespace m { struct S { struct X {}; }; }
template<class T, class U> constexpr bool v = false;
template<class T> constexpr bool v<T, decltype(void(sizeof(int T::X::*)))> = true;
constexpr bool b = v<m::S, void>;
```

<a id="t20"></a>

### 20. `wp493::wp493_e_bitmask_in_inline_member_default`

- Crate `slip_cli`, test binary `verify_job`; defined at `crates/slip_cli/tests/verify_job/wp493.rs:268`.
- Facts: C++20, the command names `c++` with `-fclang-compat=19`. The rule pairs namespace `new_root` (after) with `old_root` (before). `stay.h` is read-only and keeps `old_root`.
- Forms: before; the image, in which `a.cpp` has `new_root` for `old_root`; and a twin of both, in which `enum Flags {` is written `enum Flags { LARGEST = 4,`.
- Asserts: the image is a mismatch with exactly two findings, both `derived_changed` and both on the side before the move only: the deduction of `old_root::Detail::operator|` for `old_root::S::Flags` (reason `place/no-holder-unit`), and the match of `old_root::enabled<type-parameter-0-0, typename enable_if<(sizeof (E::LARGEST) >= 0), void>::type>` for `<old_root::S::Flags, void>` (reason `outer/unproven`, with the deduction as its outer attempt). It is not accepted by outcome. The twin has exactly one finding, `changed` at `old_root::S::mask(int) const`, because the operator is selected before the move and the built-in one after it.
- At the trial pin: "the other three stay refused with an undecided row in place of a changed one." (this test is one of the three).
- Shape: (b), by reading: `typename enable_if<(sizeof(E::LARGEST) >= 0)>::type` in a partial specialization of the class template `enabled`; `type` stands behind the qualifier that fails. `red-expected.md` does not say which of the two places it is.

`stay.h`:

```cpp
template<bool, class T = void> struct enable_if {};
template<class T> struct enable_if<true, T> { using type = T; };

namespace old_root {
template<class E, class = void> struct enabled { static constexpr bool value = false; };
template<class E> struct enabled<E, typename enable_if<(sizeof(E::LARGEST) >= 0)>::type> {
  static constexpr bool value = true;
};
namespace Detail {
template<class E, class = typename enable_if<enabled<E>::value>::type>
E operator|(E l, E r) { return E(int(l) | int(r)); }
}
using Detail::operator|;
}
```

`a.cpp (before)`:

```cpp
#include "stay.h"

namespace old_root {
struct S {
  enum Flags { A = 1, B = 2 };
  int mask(int i = A | B) const { return i; }
};
}
```

`a.cpp (after)`:

```cpp
#include "stay.h"

namespace new_root {
struct S {
  enum Flags { A = 1, B = 2 };
  int mask(int i = A | B) const { return i; }
};
}
```

<a id="t21"></a>

### 21. `wp493::wp493_e_bitmask_in_inline_member_local`

- Crate `slip_cli`, test binary `verify_job`; defined at `crates/slip_cli/tests/verify_job/wp493.rs:248`.
- Facts: C++20, the command names `c++` with `-fclang-compat=19`. The rule pairs namespace `new_root` (after) with `old_root` (before). `stay.h` is read-only and keeps `old_root`.
- Forms: before; the image, in which `a.cpp` has `new_root` for `old_root`; and a twin of both, in which `enum Flags {` is written `enum Flags { LARGEST = 4,`.
- Asserts: the image is a mismatch with exactly two findings, both `derived_changed` and both on the side before the move only: the deduction of `old_root::Detail::operator|` for `old_root::S::Flags` (reason `place/no-holder-unit`), and the match of `old_root::enabled<type-parameter-0-0, typename enable_if<(sizeof (E::LARGEST) >= 0), void>::type>` for `<old_root::S::Flags, void>` (reason `outer/unproven`, with the deduction as its outer attempt). It is not accepted by outcome. The twin has exactly one finding, `changed` at `old_root::S::isValidAccessSpecifier() const`, because the operator is selected before the move and the built-in one after it.
- At the trial pin: "the other three stay refused with an undecided row in place of a changed one." (this test is one of the three).
- Shape: (b), by reading: `typename enable_if<(sizeof(E::LARGEST) >= 0)>::type` in a partial specialization of the class template `enabled`; `type` stands behind the qualifier that fails. `red-expected.md` does not say which of the two places it is.

`stay.h`:

```cpp
template<bool, class T = void> struct enable_if {};
template<class T> struct enable_if<true, T> { using type = T; };

namespace old_root {
template<class E, class = void> struct enabled { static constexpr bool value = false; };
template<class E> struct enabled<E, typename enable_if<(sizeof(E::LARGEST) >= 0)>::type> {
  static constexpr bool value = true;
};
namespace Detail {
template<class E, class = typename enable_if<enabled<E>::value>::type>
E operator|(E l, E r) { return E(int(l) | int(r)); }
}
using Detail::operator|;
}
```

`a.cpp (before)`:

```cpp
#include "stay.h"

namespace old_root {
struct S {
  enum Flags { HaveGV = 1, ReadOnly = 2, WriteOnly = 4 };
  int bits = 0;
  bool isValidAccessSpecifier() const {
    unsigned BadAccessMask = ReadOnly | WriteOnly;
    return (bits & BadAccessMask) != BadAccessMask;
  }
};
}
```

`a.cpp (after)`:

```cpp
#include "stay.h"

namespace new_root {
struct S {
  enum Flags { HaveGV = 1, ReadOnly = 2, WriteOnly = 4 };
  int bits = 0;
  bool isValidAccessSpecifier() const {
    unsigned BadAccessMask = ReadOnly | WriteOnly;
    return (bits & BadAccessMask) != BadAccessMask;
  }
};
}
```

In both tests `stay.h` begins with two empty lines, left out here.

## Group 2: certificates lost at another place (4)

<a id="t22"></a>

### 22. `wp386_k2_optional_eq_verified_since_kiln_wp5139`

- Crate `slip_cli`, test binary `verify_wrong_images`; defined at `crates/slip_cli/tests/verify_wrong_images.rs:1292`.
- Facts: C++17, the database names `clang++-19`, with `-I. -Idep`. The standard library is that of the host; the loss is with libstdc++ 14. `n::M` moves to `b`; three names of `n` are declared as kept. Fixture: `crates/slip_cli/tests/wrong-images/wp386/k2-optional-eq/`.
- Asserts: the image is right and must be accepted: no declared line is refused and the verdict is `verified`.
- At the trial pin: "**a right image, accepted before, refused now**; with libstdc++ 13 (level 22) and with g++ 14 (level 22) at C++17 still verified". The form is given there as "`std::__optional_eq_t<M, M>` of libstdc++ 14, C++17, beside a class derived from `std::optional<int>` with an `operator==`".

`a.cpp (before)`:

```cpp
#include <optional>
namespace n {
struct MA : std::optional<int> {};
bool operator==(MA, std::nullopt_t);
inline MA copy(const MA &x) { return x; }
struct M {
  int v;
  friend bool operator==(const M &l, const M &r) { return l.v == r.v; }
};
} // namespace n
bool eq(const std::optional<n::M> &x, const std::optional<n::M> &y) { return x == y; }
```

`a.cpp (after)`:

```cpp
#include <optional>
namespace n {
struct MA : std::optional<int> {};
bool operator==(MA, std::nullopt_t);
inline MA copy(const MA &x) { return x; }
} // namespace n
namespace b {
struct M {
  int v;
  friend bool operator==(const M &l, const M &r) { return l.v == r.v; }
};
} // namespace b
bool eq(const std::optional<b::M> &x, const std::optional<b::M> &y) { return x == y; }
```

`rule`:

```text
relocate n => :: b
kept n::MA
kept n::operator==(n::MA, std::nullopt_t)
kept n::copy(const n::MA &)
```

`expect (what the test checks)`:

```text
accept
```

<a id="t23"></a>

### 23. `wp391_nested_attempts_left`

- Crate `slip_cli`, test binary `verify_wrong_images`; defined at `crates/slip_cli/tests/verify_wrong_images.rs:1303`.
- Facts: C++17, the database names `clang++`, with `-I. -Idep -fclang-compat=19`. `legacy::h` (the template) moves to `acme`; the other names of `legacy` are declared as kept. Fixture: `crates/slip_cli/tests/wrong-images/wp391/a1-nested-attempts-left/`.
- Asserts: the image is right (exit code 2 before and after), but it is a mismatch with exactly two findings, both `derived_changed`: `legacy::HasF::<operands>` and `legacy::is_detected::<operands>`. The attempts made inside the deduction (two aliases and the match of `detector`) must not be findings.
- At the trial pin: "refused before and after, more rows"; "the certificate of `detector<void, HasF, int>` is lost at the `void_t` of the partial specialization".

`a.cpp (before)`:

```cpp
namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
}
namespace legacy {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = kit::false_type; };
template <template <class...> class Op, class... Args> struct detector<kit::void_t<Op<Args...>>, Op, Args...> { using value_t = kit::true_type; };
template <template <class...> class Op, class... Args> using is_detected = typename detector<void, Op, Args...>::value_t;
template <class T> using HasF = decltype(kit::declval<T>().f());
template <class T> kit::enable_if_t<is_detected<HasF, T>::value, int> h(const T &) { return 1; }
inline int h(int) { return 2; }
inline int use() { return h(3); }
}
int main() { return legacy::use(); }
```

`a.cpp (after)`:

```cpp
namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
}
namespace legacy {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = kit::false_type; };
template <template <class...> class Op, class... Args> struct detector<kit::void_t<Op<Args...>>, Op, Args...> { using value_t = kit::true_type; };
template <template <class...> class Op, class... Args> using is_detected = typename detector<void, Op, Args...>::value_t;
template <class T> using HasF = decltype(kit::declval<T>().f());
}
namespace acme {
template <class T> kit::enable_if_t<::legacy::is_detected<::legacy::HasF, T>::value, int> h(const T &) { return 1; }
}
namespace legacy {
inline int h(int) { return 2; }
inline int use() { return h(3); }
}
int main() { return legacy::use(); }
```

`rule`:

```text
relocate legacy => :: acme
kept legacy::detector
kept legacy::is_detected
kept legacy::HasF
kept legacy::h(int)
kept legacy::use()
```

`expect (what the test checks)`:

```text
declare ok
states mismatch
no finding derived_changed bindings in alias legacy::HasF<int>
no finding derived_changed bindings in alias kit::enable_if_t<false, int>
no finding derived_changed bindings in the match of legacy::detector<void, template-parameter-0-0, type-parameter-0-1...> for <void, legacy::HasF, int>
finding derived_changed legacy::HasF::<operands>
finding derived_changed legacy::is_detected::<operands>
findings 2
```

<a id="t24"></a>

### 24. `wp391_nested_outer_callee_changed`

- Crate `slip_cli`, test binary `verify_wrong_images`; defined at `crates/slip_cli/tests/verify_wrong_images.rs:1304`.
- Facts: C++17, the database names `clang++`, with `-I. -Idep -fclang-compat=19`. `outer::legacy` moves to `acme`. Fixture: `crates/slip_cli/tests/wrong-images/wp391/w1-nested-outer-callee-changed/`.
- Asserts: the image is wrong (exit code 2 before, 4 after) and is a mismatch with exactly the seven findings, fields and reasons of `expect`.
- At the trial pin: "refused before and after, more rows"; "the certificate of `detector<void, HasF, int>` is lost at the `void_t` of the partial specialization".

`a.cpp (before)`:

```cpp
namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
}
inline int h(long) { return 4; }
namespace outer {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = kit::false_type; };
template <template <class...> class Op, class... Args> struct detector<kit::void_t<Op<Args...>>, Op, Args...> { using value_t = kit::true_type; };
template <template <class...> class Op, class... Args> using is_detected = typename detector<void, Op, Args...>::value_t;
template <class T> using HasF = decltype(kit::declval<T>().f());
template <class T> kit::enable_if_t<is_detected<HasF, T>::value, int> h(const T &) { return 1; }
inline int h(int) { return 2; }
namespace legacy {
inline int use() { return h(3); }
}
}
int main() { return outer::legacy::use(); }
```

`a.cpp (after)`:

```cpp
namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
}
inline int h(long) { return 4; }
namespace outer {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = kit::false_type; };
template <template <class...> class Op, class... Args> struct detector<kit::void_t<Op<Args...>>, Op, Args...> { using value_t = kit::true_type; };
template <template <class...> class Op, class... Args> using is_detected = typename detector<void, Op, Args...>::value_t;
template <class T> using HasF = decltype(kit::declval<T>().f());
template <class T> kit::enable_if_t<is_detected<HasF, T>::value, int> h(const T &) { return 1; }
inline int h(int) { return 2; }
}
namespace acme {
inline int use() { return h(3); }
}
int main() { return acme::use(); }
```

`rule`:

```text
relocate outer::legacy => :: acme
```

`expect (what the test checks)`:

```text
declare ok
states mismatch
finding changed outer::legacy::use()
finding derived_changed bindings in deduction of template <class> typename enable_if<is_detected<outer::HasF, T>::value, int>::type outer::h(const type-parameter-0-0 &)<int>
finding derived_changed bindings in alias kit::enable_if_t<false, int>
finding derived_changed bindings in alias outer::HasF<int>
finding derived_changed bindings in the match of outer::detector<void, template-parameter-0-0, type-parameter-0-1...> for <void, outer::HasF, int>
finding derived_changed outer::HasF::<operands>
finding derived_changed outer::is_detected::<operands>
findings 7
group_field outer::legacy::use() => ImplicitCastExpr
group_reason bindings in deduction of template <class> typename enable_if<is_detected<outer::HasF, T>::value, int>::type outer::h(const type-parameter-0-0 &)<int> => holder/differs
group_reason bindings in alias kit::enable_if_t<false, int> => outer/unproven
group_reason bindings in alias outer::HasF<int> => outer/unproven
group_reason bindings in the match of outer::detector<void, template-parameter-0-0, type-parameter-0-1...> for <void, outer::HasF, int> => outer/unproven
group_reason outer::HasF::<operands> => -
class 1 1 changed ImplicitCastExpr
class 1 1 derived_changed holder/differs
class 1 2 derived_changed no_pair
class 1 3 derived_changed outer/unproven
```

<a id="t25"></a>

### 25. `cases::render_wp221_libcxx_class_traits_has_xxx`

- Crate `slip_cli`, test binary `relocate_render_verify`; defined at `crates/slip_refactor/tests/relocate_render.rs:8632`.
- Facts: C++20, the database of the verify step names `clang++`, with `-I. -Idep` and no level. `legacy` moves to `acme`. Nothing is read-only.
- Forms: the first pair of files under no policy and under each of five policy lines, one at a time: `stay legacy::has_pointer`, `stay legacy::has_element_type`, `stay legacy::false_type`, `stay legacy::void_t`, `stay legacy::K`. The second `x.h`, in which macros open and close the namespace, under no policy and under `stay legacy::K`.
- Asserts: each invocation of the macro is one piece of text, holds the template it writes and ends on one side; clang++ accepts both images; `slip verify` says `verified` for every image (no exception for this test is recorded). For the last form the image has `} namespace acme { struct false_type` and `} namespace legacy { struct K`, and the program exits alike before and after.
- At the trial pin: "verified before, accepted by outcome now"; the place is "The place that counts is the first argument of the specialization, `Tp`. Written without the macro, the same specialization keeps its certificate:"
- The partial specialization is written by a macro. The work package has a shorter program of the same form, given last.

`x.h`:

```cpp
namespace legacy {
struct false_type { static const bool value = false; };
struct true_type { static const bool value = true; };
template <class...> using void_t = void;
// clang-format off
#define CLASS_TRAITS_HAS_XXX(NAME, PROPERTY) \
  template <class _Tp, class = void> \
  struct NAME : false_type {}; \
  template <class _Tp> \
  struct NAME<_Tp, void_t<typename _Tp::PROPERTY> > : true_type {}
// clang-format on

CLASS_TRAITS_HAS_XXX(has_pointer, pointer);
CLASS_TRAITS_HAS_XXX(has_element_type, element_type);
struct P { using element_type = int; };
struct K { int v; };
}
```

`m.cpp (both forms)`:

```cpp
#include "x.h"
int main() { return !legacy::has_pointer<legacy::K>::value && legacy::has_element_type<legacy::P>::value ? 0 : 1; }
```

`x.h (the namespace opened by a macro)`:

```cpp
#define BEGIN_NS namespace legacy {
#define END_NS }
BEGIN_NS
struct false_type { static const bool value = false; };
struct true_type { static const bool value = true; };
template <class...> using void_t = void;
// clang-format off
#define CLASS_TRAITS_HAS_XXX(NAME, PROPERTY) \
  template <class _Tp, class = void> \
  struct NAME : false_type {}; \
  template <class _Tp> \
  struct NAME<_Tp, void_t<typename _Tp::PROPERTY> > : true_type {}
// clang-format on

CLASS_TRAITS_HAS_XXX(has_pointer, pointer);
CLASS_TRAITS_HAS_XXX(has_element_type, element_type);
struct P { using element_type = int; };
struct K { int v; };
END_NS
```

`the short form, from the work package`:

```cpp
template <class...> using void_t = void;
#define HAS(NAME, PROPERTY) \
  template <class Tp, class = void> struct NAME { static const bool value = false; }; \
  template <class Tp> struct NAME<Tp, void_t<typename Tp::PROPERTY>> { static const bool value = true; }
HAS(has_pointer, pointer);
struct K {};
int main() { return has_pointer<K>::value; }
```

The test marks the names that a move respells. The marks are left out here, as the test does when it writes the files.

## Group 3: right programs that the trial pin loses (5)

The test runs `slip migrate run --from legacy --to acme`, with a database that names clang++ 19. "Engine" is `--judged-control --judge-rounds 40`, "ladders" is `--site-ladders`, "ordinary" is neither. `dep/` is read-only.

> **The first two rows fall where a read-only header already opens the destination.** Without that they are published. Both have one changed row of a template of that header, which is the kind that WP-799 gives to the comparison.

<a id="t26"></a>

### 26. `failed_lookup::wp802_an_unrelated_function_in_the_destination_is_published`

- Crate `slip_cli`, test binary `migrate_run`; defined at `crates/slip_cli/tests/migrate_run/failed_lookup.rs:160`.
- Facts: C++17, C++20 and C++23; engine and ladders, both with `--judge-rounds 40`. The policy is empty. The run also gets a header `dep/lookup.h` that no file includes.
- Asserts: for both programs, at each standard and in both modes, the run ends `refusal_free` with a patch, and the published image returns 7 with clang++ 19 and g++ 14, as before the move.
- At the trial pin (`alias`): "one `DerivedChanged` row: the alias `al<E>` of the read-only header"; (`later_class`): "one `DerivedChanged` row: the match of `Y<U, decltype(void(hit(U())))>` of the read-only header". Lost by "engine, ladders", Kiln WP-5745, by build.

#### 26, program `later_class`

`dep/dep.h`:

```cpp
#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };

template <class U, class Z = void> struct Y { };
template <class U> struct Y<U, decltype(void(hit(U())))> { using type = int; };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(typename Y<T>::type())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hat(Any); }
#endif
```

`m.cpp`:

```cpp
#include "dep/dep.h"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include "dep/dep.h"
int main() { return run(); }
```

#### 26, program `alias`

`dep/dep.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hat(const K<int> &); }
template <class U> using al = decltype(miss(U()));
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(al<T>() + hit(T()))>::type> { static constexpr int v = 9; };
```

`m.cpp`:

```cpp
#include "dep/dep.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

<a id="t27"></a>

### 27. `wp630_kept_root::wp630_a_trait_whose_failed_attempt_vanishes_moves`

- Crate `slip_cli`, test binary `migrate_run`; defined at `crates/slip_cli/tests/migrate_run/wp630_kept_root.rs:127`.
- Facts: C++17 and C++23; engine and ladders (the ladders without `--judge-rounds`).
- Asserts: the run ends `refusal_free`, `slip verify` says `verified` for the image, the patch has `kit::show(acme::Info`, and the program returns 40 before and after with g++ 13 (if the host has it), g++ 14 and clang++ 19.
- At the trial pin: rejected by "an undecided row"; lost by "engine, ladders", Kiln WP-5745.

`dep/d.h`:

```cpp
#pragma once
#include <type_traits>
#include <utility>
namespace legacy {
struct raw_stream { int n = 0; };
inline raw_stream &operator<<(raw_stream &s, int v) { s.n += v; return s; }
template <typename S, typename T>
std::enable_if_t<!std::is_reference_v<S> && std::is_base_of_v<raw_stream, S>, S &&> operator<<(S &&s, const T &v) {
  s << v;
  return std::move(s);
}
}
```

`dep/kit.h`:

```cpp
#pragma once
#include <utility>
namespace kit {
struct sink { int n = 0; };
struct blocker {};
void operator<<(blocker, blocker);
struct stream_printer {
  template <class T> static auto print(const T &v, sink *s) -> decltype((void)(*s << v)) { *s << v; }
};
struct fallback_printer {
  template <class T> static void print(const T &, sink *s) { s->n += 40; }
};
template <class T, class E, class P, class... Ps> struct find_first : find_first<T, E, Ps...> {};
template <class T, class P, class... Ps>
struct find_first<T, decltype(P::print(std::declval<const T &>(), nullptr)), P, Ps...> { using type = P; };
template <class T> int show(const T &v) {
  sink s;
  find_first<T, void, stream_printer, fallback_printer>::type::print(v, &s);
  return s.n;
}
}
```

`a.h`:

```cpp
#pragma once
namespace legacy {
struct Info {
int v;
};
}
```

`a.cpp`:

```cpp
#include "dep/d.h"
#include "dep/kit.h"
#include "a.h"
int main() { return kit::show(legacy::Info{3}); }
```

<a id="t28"></a>

### 28. `wp630_known_base::wp630_known_loss_a_harmless_dependent_base_keeps_the_file`

- Crate `slip_cli`, test binary `migrate_run`; defined at `crates/slip_cli/tests/migrate_run/wp630_known_base.rs:418`.
- Facts: C++20 and C++23; engine. An empty `dep/dep.h` is beside the file and not included.
- Forms: one template, with `BASE` replaced: `direct` = `A<T>`, `above` = `M<T>`, `member` = `P`, `ordinary` = `Z`. **Only `ordinary` is lost at the trial pin.**
- Asserts: `ordinary` ends `refusal_free`, is `verified`, and its patch has `l.acme::B::m()`. The other three end `base_verified` with an empty patch after a refused image, a known loss. The program returns 4 before the edit, and after it where an image is published, with clang++ 19 and g++.
- At the trial pin (`ordinary`): lost by the engine, rejected by "a diagnostic, below", Kiln WP-5792, by changelog. In the work package: "In the other three with a diagnostic the image does not compile, so no comparison brings them back."

`a.cpp, form ordinary`:

```cpp
namespace legacy { struct B { int m() { return 4; } }; }
struct Z {};
template <class T> struct A {};
template <class T> struct M : A<T> {};
template <class T> struct O {
struct P {};
struct L : Z, legacy::B {};
static int g() { L l; return l.legacy::B::m(); }
};
int main() { return O<int>::g(); }
```

`a.cpp, the template`:

```cpp
namespace legacy { struct B { int m() { return 4; } }; }
struct Z {};
template <class T> struct A {};
template <class T> struct M : A<T> {};
template <class T> struct O {
struct P {};
struct L : BASE, legacy::B {};
static int g() { L l; return l.legacy::B::m(); }
};
int main() { return O<int>::g(); }
```

<a id="t29"></a>

### 29. `wp630_known_base::wp802_a_specialization_whose_base_hides_nothing_moves`

- Crate `slip_cli`, test binary `migrate_run`; defined at `crates/slip_cli/tests/migrate_run/wp630_known_base.rs:477`.
- Facts: C++20 and C++23; engine and ladders. An empty `dep/dep.h` is beside the file and not included.
- Asserts: every compiler (g++ 13 if there, g++ 14, clang++ 19) returns 4 for the program and for its image, and the run ends `refusal_free` with a patch in both modes.
- At the trial pin: lost by the engine, rejected by "`use of undeclared identifier 'legacy'`", Kiln WP-5792, by changelog. In the work package: "In the other three with a diagnostic the image does not compile, so no comparison brings them back."
- The wrong twin, `wp802_a_specialization_that_adds_a_hiding_base_is_not_published`, is the same text with `Hides` for `Plain` in the last specialization. It must stay unpublished (clang++ gives 50 before the move).

`a.cpp`:

```cpp
namespace legacy {
struct B { int m() { return 4; } };
struct OB { int m() { return 50; } };
namespace In { typedef B IB; }
}
struct Hides : legacy::OB {
struct legacy { typedef ::legacy::OB B; };
};
struct Plain {};
template <class T> struct A {
struct P : legacy::B {};
static int g() { P p; return p.legacy::B::m(); }
};
template <> struct A<int>::P : Plain, ::legacy::B {};
int main() { return A<int>::g(); }
```

<a id="t30"></a>

### 30. `wp630_known_base::wp802_an_alias_that_no_specialization_rebinds_moves`

- Crate `slip_cli`, test binary `migrate_run`; defined at `crates/slip_cli/tests/migrate_run/wp630_known_base.rs:543`.
- Facts: C++20 and C++23; engine, ladders and ordinary. `dep/dep.h` is read-only and declares `legacy::Base`, `AL`, `OB` and `Rd`, which therefore stay.
- Asserts: every compiler (g++ 13 if there, g++ 14, clang++ 19) returns 1 for the program and for its image, and the run ends `refusal_free` with a patch in all three modes.
- At the trial pin: lost by "engine, ordinary", rejected by "`use of undeclared identifier 'AL'` (engine)", Kiln WP-5792, by changelog. In the work package: "In the other three with a diagnostic the image does not compile, so no comparison brings them back."
- The wrong twin, `wp802_a_specialization_that_rebinds_an_alias_is_not_published`, is the same text with `int` for `char` in `legacy::Q<char>`. It must stay unpublished (clang++ gives 2, g++ gives 1).

`dep/dep.h`:

```cpp
namespace legacy {
struct Base { int m() { return 1; } };
using AL = Base;
struct OB { int m() { return 2; } };
struct Rd { using AL = OB; };
}
```

`a.cpp`:

```cpp
#include "dep/dep.h"
namespace legacy {
template <class T> struct Q {
struct K : Base {};
int g(K *k) { return k->AL::m(); }
};
template <> struct Q<int>::K : Base, OB, Rd {};
}
int main() {
using Q = legacy::Q<char>;
Q::K k;
return Q{}.g(&k);
}
```
