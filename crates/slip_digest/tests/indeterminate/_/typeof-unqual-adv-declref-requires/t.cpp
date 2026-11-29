#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 3 / BUG C & D):
// Non-dependent DeclRefExpr/MemberExpr template_args and qualifier in function
// bodies and keyed requires-clauses, plus cast_written_type in requires-clauses.
template <class X> constexpr int v = __is_same(X, const int);
constexpr int k_v = v<const _Atomic int>;
template <class X> struct Box { static constexpr int val = __is_same(X, const int); };
constexpr int k_b = Box<const _Atomic int>::val;
struct Mem {
    template <class X> int m() { return __is_same(X, const int); }
};
int k_m = Mem{}.m<const _Atomic int>();

int body_v() { return v<const __typeof_unqual__(_Atomic int)>; }
int body_b() { return Box<const __typeof_unqual__(_Atomic int)>::val; }
int body_m(Mem s) { return s.m<const __typeof_unqual__(_Atomic int)>(); }
int body_clean_v() { return v<const _Atomic int>; }
int body_clean_b() { return Box<const _Atomic int>::val; }
int body_clean_m(Mem s) { return s.m<const _Atomic int>(); }

template <class T> void req_v(T) requires (v<const __typeof_unqual__(_Atomic int)> == 0);
template <class T> void req_b(T) requires (Box<const __typeof_unqual__(_Atomic int)>::val == 0);
template <class T> void req_cast(T t) requires (sizeof(static_cast<__typeof_unqual__(T) &>(t)) > 0);
template <class T> void req_clean_v(T) requires (v<const _Atomic int> == 0);

template <class T> void caller_req_v(T t) { req_v(t); }
template <class T> void caller_req_b(T t) { req_b(t); }
template <class T> void caller_req_cast(T t) { req_cast(t); }
template <class T> void caller_req_clean_v(T t) { req_clean_v(t); }
