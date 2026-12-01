// errors: yes
#include "side.h"
// std: c++20
// WP-218 fix round 2, N-1 (review b, `.build/review-218/b/clang/q2.cpp` V=3;
// `.build/impl-218-fr2/v/ttp.cpp` V=8): Kiln rejects valid code. In the
// instantiation `f<int>`, Kiln types `new H2(t)` as `H2<int> *` but the
// `auto *p` it initializes as `H2 *` ("cannot initialize a variable of type
// 'H2 *' with an rvalue of type 'H2<int> *'"); clang 19 deduces `p` as
// `H2<int> *`. Sent to kiln-helper in the 2026-12-03 batch. Today the error
// fails closed: the units it touches are indeterminate. After the Kiln fix
// the TU has no error: drop `// errors: yes` and move the file to an `equal`
// pair (nothing in it is refused `kiln/var-template-ctad-undeduced`).
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
template <class T> void f(T t) { auto *p = new H2(t); delete p; }
void u() { f(1); }
