namespace lib { int foo(int,int); int bar(int,int);
template <class... T> int head(int a) { return foo(a, 2); }
template <class... T> requires (sizeof...(T) > 0) int constrained(int a) { return foo(a, 2); }
template <class...> struct result { using type = int; };
template <class... T> typename result<T...>::type leading(int a) { return foo(a, 2); }
template <class... T> struct box { int each(int a) { return foo(a, 2); } };
template <class... T> struct sibling {
  int each(int a) { return foo(a, 2); }
  int other(T... ts) { return sizeof...(ts); }
};
template <class... X> struct list { int n = 0; };
template <class... T> struct alias {
  using items = list<T...>;
  int each(int a) { items l; (void)l; return foo(a, 2); }
};
template <class T> int generic(T t) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  return r + [](auto v) { return v; }(0);
}
template <class... T> int fragment(int a) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  r +=
#include "frag.inc"
  ;
  return r + a;
}
template <class T> struct member { int get() { return foo(1, 2); } T t; };
template <class... T> struct ool { int each(int a); int uses(T... t); };
template <class... T> int ool<T...>::each(int a) { return foo(a, 2); }
template <class... T> struct mt { template <class U> int each(U u) { return foo(1, 2); } template <class... V> int var(V... v) { return 0; } };
template <class... T> int headdef(int a, int b = 3);
template <class... T> int headdef(int a, int b) { return foo(a, b); }
template <class... T, int N = sizeof...(T)> int defarg_names(int a) { return foo(a, 2); }
template <class... T> int unnamed_lambda_head(int a) { return foo(a, 2) + []<class... X>() { return 0; }(); }
template <class U> int clean_with_local(U u) { struct L { int m(int a) { return foo(a, 2); } }; return L().m(1); }
}
int ua() {
  return lib::head<int, long>(1) + lib::constrained<int, long>(1) + lib::leading<int, long>(1)
      + lib::box<int, long>{}.each(1) + lib::sibling<int, long>{}.each(1)
      + lib::alias<int, long>{}.each(1) + lib::generic(1)
      + lib::fragment<int, long>(1) + lib::member<int>().get() + lib::ool<int, long>{}.each(1)
      + lib::mt<int, long>{}.each(1) + lib::headdef<int, long>(1) + lib::defarg_names<int, long>(1)
      + lib::unnamed_lambda_head<int>(1) + lib::clean_with_local(1);
}
