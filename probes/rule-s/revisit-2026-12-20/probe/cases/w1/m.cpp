namespace lib { int foo(int,int);
template <class C> concept Any = true;
template <class U> int w1_defarg_invented(U u, int d = [](auto... w) { return 0; }(1)) { return foo(1, 2) + d; }
template <class U> int w1_defarg_explicit(U u, int d = []<class... X>() { return 0; }()) { return foo(1, 2) + d; }
template <class U> int w1_defarg_constrained(U u, int d = []<Any... X>() { return 0; }()) { return foo(1, 2) + d; }
template <class U> int w1_defarg_unused(U u, int d = []<Any... X>() { return 0; }()) { return foo(1, 2); }
template <class U> auto w1_trailing(U u) -> decltype([]<class... X>() { return 0; }()) { return foo(1, 2); }
template <class U> int w1_noexcept(U u) noexcept(noexcept([]<class... X>() { return 0; }())) { return foo(1, 2); }
template <class U, int N = []<class... X>() { return 0; }()> int w1_own_head_default(U u) { return foo(1, 2); }
template <class U> int w1_head_in_head(U u, int d = []<int N = [](auto... w) { return 0; }(1)>() { return N; }()) { return foo(1, 2) + d; }
template <class U> int w1_ttp(U u, int d = []<template <class...> class TT>() { return 0; }()) { return foo(1, 2) + d; }
template <class U> int w1_body_ttp(U u) { auto l = []<template <class...> class TT>() { return 0; }; (void)l; return foo(1, 2); }
template <class U> struct K { int nsdmi = []<class... X>() { return 0; }(); int m(int a) { return foo(a, 2); } };
template <class U> int w1_decl_spec(U u) { decltype([]<class... X>() { return 0; }) *p = nullptr; (void)p; return foo(1, 2); }
template <class U> int w1_clean(U u, int d = [](auto w) { return 0; }(1)) { return foo(1, 2) + d; }
}
int ua() { return lib::w1_defarg_invented(1) + lib::w1_defarg_explicit(1) + lib::w1_defarg_constrained(1) + lib::w1_defarg_unused(1, 2)
  + lib::w1_trailing(1) + lib::w1_noexcept(1) + lib::w1_own_head_default(1) + lib::w1_head_in_head(1) + lib::w1_ttp(1, 2) + lib::w1_body_ttp(1)
  + lib::K<int>().m(1) + lib::w1_decl_spec(1) + lib::w1_clean(1); }
