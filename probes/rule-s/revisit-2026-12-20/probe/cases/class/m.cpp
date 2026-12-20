namespace lib { int foo(int,int);
template <class... X> struct list {};
template <class U> struct HasVarMember { template <class... V> int var(V... v) { return 0; } int plain(int a) { return foo(a, 2); } };
template <class U> struct HasPartial { template <class A, class B = void> struct In {}; template <class... X> struct In<list<X...>> {}; int plain(int a) { return foo(a, 2); } };
template <class U> struct HasFriend { template <class... X> friend int fr(X... x); int plain(int a) { return foo(a, 2); } };
template <class... T> struct Outer { template <class U> struct Inner { int plain(int a); }; };
template <class... T> template <class U> int Outer<T...>::Inner<U>::plain(int a) { return foo(a, 2); }
template <class U> struct Spec { int plain(int a) { return foo(a, 2); } };
template <class... T> struct Spec<list<T...>> { int plain(int a) { return foo(a, 2); } };
}
int ua() { return lib::HasVarMember<int>().plain(1) + lib::HasPartial<int>().plain(1) + lib::HasFriend<int>().plain(1)
  + lib::Outer<int, long>::Inner<int>().plain(1) + lib::Spec<int>().plain(1) + lib::Spec<lib::list<int, long>>().plain(1); }
