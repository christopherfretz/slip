namespace lib { int foo(int,int);
template <class... X> struct list {};
template <class... T> int fwd(int a, int b = int(sizeof...(T)));
template <class... T> int fwd(int a, int b) { return foo(a, b); }
template <class... T> int group(int a) { list<T...> x, y; (void)x; (void)y; return foo(a, 2); }
template <class U> int bind_unused(U u) { struct S { int a, b; } s{1, 2}; auto [first, ...rest] = s; return foo(1, 2) + first; }
template <class U> int defarg_head_unused(U u, int d = []<class... X>() { return 0; }()) { return foo(1, 2); }
template <class U> int defarg_ttp_unused(U u, int d = sizeof([]<template <class...> class TT>() { return 0; })) { return foo(1, 2); }
template <class U> int defarg_name(U u, int d = [](auto... w) { return int(sizeof...(w)); }(1)) { return foo(1, 2); }
template <class... T> int proto(int a) { int (*fp)(T... p) = nullptr; (void)fp; return foo(a, 2); }
template <class U> struct FriendDef { friend int fd(FriendDef, int a) { return [](auto... w) { return 0; }(a); } int plain(int a) { return foo(a, 2); } };
template <class U> struct Nsdmi { int a = [](auto... w) { return 0; }(1); int plain(int x) { return foo(x, 2); } };
template <class... T> struct sibling { int each(int a) { return foo(a, 2); } int other(T... ts) { return sizeof...(ts); } };
template <class U> struct CleanClass { int plain(int x) { return foo(x, 2); } };
template <class U> int clean(U u) { return foo(1, 2); }
}
int ua() { lib::FriendDef<int> f; return lib::fwd<int, long>(1) + lib::group<int, long>(1) + lib::bind_unused(1) + lib::defarg_head_unused(1, 2) + lib::defarg_ttp_unused(1, 2)
  + lib::defarg_name(1, 2) + lib::proto<int, long>(1) + fd(f, 1) + f.plain(1) + lib::Nsdmi<int>().plain(1) + lib::sibling<int, long>().each(1) + lib::CleanClass<int>().plain(1) + lib::clean(1); }
