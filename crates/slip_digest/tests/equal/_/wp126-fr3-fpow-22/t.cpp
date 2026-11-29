// std: c++20
#include "side.h"
// WP-126 FR3 (SF1): a non-dependent type reused 2^22 times in a friend class
// template's head (the review's `fpow` probe at n = 22): the memos serve a type
// that holds no template parameter while the head is written relative to its
// depth (`Walk::type_digest`), so this takes well under a second, not minutes.
// `tests/equal.rs` `wp126_fr3_fpow_22_is_fast` bounds its time.
using T0 = int;
using T1 = void(*)(T0, T0);
using T2 = void(*)(T1, T1);
using T3 = void(*)(T2, T2);
using T4 = void(*)(T3, T3);
using T5 = void(*)(T4, T4);
using T6 = void(*)(T5, T5);
using T7 = void(*)(T6, T6);
using T8 = void(*)(T7, T7);
using T9 = void(*)(T8, T8);
using T10 = void(*)(T9, T9);
using T11 = void(*)(T10, T10);
using T12 = void(*)(T11, T11);
using T13 = void(*)(T12, T12);
using T14 = void(*)(T13, T13);
using T15 = void(*)(T14, T14);
using T16 = void(*)(T15, T15);
using T17 = void(*)(T16, T16);
using T18 = void(*)(T17, T17);
using T19 = void(*)(T18, T18);
using T20 = void(*)(T19, T19);
using T21 = void(*)(T20, T20);
using T22 = void(*)(T21, T21);
namespace N {
template<class U, T22 p> struct X;
struct S {
#ifdef B
  template<class U, T22 p> friend struct N::X;
#else
  template<class U, T22 p> friend struct X;
#endif
};
}
