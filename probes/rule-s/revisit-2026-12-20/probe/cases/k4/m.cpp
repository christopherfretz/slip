namespace lib { int foo(int,int);
template <class... X> struct list {};
template <class... T> int k4_alias_proto(int a) { using F = int(T... p); (void)sizeof(F *); return foo(a, 2); }
template <class... T> int k4_targ_proto(int a) { list<int(T... p)> x; (void)x; return foo(a, 2); }
template <class... T> int k4_sizeof_proto(int a) { return foo(a, 2) + int(sizeof(int (*)(T... p))); }
template <class... T> int k4_cast_proto(int a) { (void)static_cast<int (*)(T... p)>(nullptr); return foo(a, 2); }
template <class U> int k4_ttp_row(U u, int d = []<template <class... Q, Q... v> class TT>() { return 0; }) { return foo(1, 2); }
template <class U> int k4_ttp_only(U u, int d = sizeof([]<template <class...> class TT>() { return 0; })) { return foo(1, 2); }
template <class U> int k4_body_ttp(U u) { auto l = []<template <class...> class TT>() { return 0; }; (void)l; return foo(1, 2); }
template <class U> int k4_local_fn(U u) { struct L { static int f(int a) { return [](auto... w) { return 0; }(a); } }; return foo(1, 2) + L::f(1); }
template <class U> int k4_init_cap(U u) { auto l = [](auto... w) { return [...c = w] { return sizeof...(c); }(); }; return foo(1, 2) + int(l(1)); }
template <class U> int k4_lambda_in_nttp_arg(U u) { list<decltype([](auto... w) { return 0; })> x; (void)x; return foo(1, 2); }
template <class U> int k4_cond(U u) { if (auto l = [](auto... w) { return 1; }; l(1)) return foo(1, 2); return 0; }
template <class U> int k4_requires_lambda(U u) requires requires { [](auto... w) { return 0; }; } { return foo(1, 2); }
template <class U> int k4_clean(U u) { return foo(1, 2); }
template <class U> struct KC { int a = [](auto... w) { return 0; }(1); int m(int x) { return foo(x, 2); } static inline int s = [](auto... w) { return 0; }(1); };
int abbreviated(auto... v) { return foo(1, 2); }
}
int ua() { return lib::k4_alias_proto<int, long>(1) + lib::k4_targ_proto<int, long>(1) + lib::k4_sizeof_proto<int, long>(1) + lib::k4_cast_proto<int, long>(1)
  + lib::k4_ttp_row(1, 2) + lib::k4_ttp_only(1) + lib::k4_body_ttp(1) + lib::k4_local_fn(1) + lib::k4_init_cap(1) + lib::k4_lambda_in_nttp_arg(1) + lib::k4_cond(1)
  + lib::k4_requires_lambda(1) + lib::k4_clean(1) + lib::KC<int>().m(1) + lib::abbreviated(1, 2); }
