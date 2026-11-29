#include "side.h"
// A limit by name (spec/digest.md §2.3, WP-156; WP-153 §13.2 B1),
// narrowed by fix round 3 to a type name (acceptance item 3): an array
// bound is a value only at the pin, in ordinary code and after
// substitution, and a type name in it joins no expression (L3) and meets
// no trigger (L4), so it moves unseen (`n::S::s` on side A, `Base::s` on
// side B under the rename; `int` both times): equal. A function name in
// a bound is `differ/_/operands-array-bound-function-name`. Fix round 6
// narrows it again: a dependent type name, substituted in a
// specialisation, is its own row and is written (ruling 1, option (b);
// `differ/_/operands-array-bound-type-name-in-specialisation`), so the
// template's bound here names `n::S::s` without depending on `T`. Site 3
// is reserved until Kiln keeps the bound as written (KR9 §5.11).
struct Base { using s = int; };
namespace n { struct S : Base {
#ifdef B
  using h = int;
#else
  using s = int;
#endif
}; }
char buf[sizeof(n::S::s)];
struct F { char m[sizeof(n::S::s)]; };
template <class T> struct A { char a[sizeof(n::S::s)]; };
A<int> a;
