namespace lib {
template <class...> struct list {};
template <class... X> int g(X...);
struct P3 { int a; int b; int c; };
template <class... T> int x01_extern_var(int a) { extern list<T...> ev; return a; }
template <class... T> int x03_requires_param(int a) { bool b = requires(T... t) { 1; }; return a; }
template <class U> int x04_head_in_defarg(U u, int d = []<int N = [](auto... w) { return 0; }(1)>() { return N; }()) { return d; }
template <class... T> int x05_nested_local(int a) { struct L { struct M { int h() { return sizeof...(T); } }; }; return a; }
template <class... T> int x06_nsdmi(int a) { struct L { int f = [] { return sizeof...(T); }(); }; return a; }
template <class... T> int x07_decltype_lambda(int a) { decltype([](T... t) { return 0; }) x; return a; }
template <class... T> struct x08 { int m; x08(int a) try : m(sizeof...(T)) {} catch (list<T...> &) {} };
template <class... T> struct x09 : list<T>... { x09(int a) : list<T>()... {} };
template <class... T> int x10_attr(int a) { alignas(T...) char buf[64]; return a; }
template <class... T> int x11_stmt_only(int a) { (void)sizeof...(T); return a; }
template <class... T> int x12_label_goto(int a) { if (a) { g(T()...); } return a; }
template <class U> int x13_defarg_explicit_head(U u, int d = []<class... X>() { return 0; }()) { return d; }
template <class U> int x14_body_explicit_head(U u) { return []<class... X>() { return 0; }(); }
template <class U> int x15_bind_unused(U u) { auto [a, ...rest] = u; return a; }
template <class... T> int x16_fnptr_param(int a, void (*cb)(T...) = nullptr) { return a; }
template <class... T> int x17_lambda_in_lambda_capture(int a, T... ts) { return [n = [&] { return sizeof...(ts); }()] { return n; }(); }
template <class... T> int x18_using_decl(int a) { using L = list<T...>; typedef list<T...> M; return a; }
template <class... T> int x19_cast_new(int a) { auto *p = new list<T...>(); delete p; return (int)sizeof(list<T...>) + a; }
template <class... T> int x20_fold(int a, T... ts) { return (a + ... + ts); }
template <class... T> int x21_trailing_lambda_ret(int a) { return [](int q) -> decltype(sizeof...(T)) { return 0; }(1); }
template <class... T> int x22_lambda_noexcept_req(int a) { return [](int q) noexcept(sizeof...(T) > 0) { return q; }(1); }
template <class... T> int x23_local_struct_field(int a) { struct L { list<T...> f; int g(list<T...> *p = nullptr) { return 0; } }; return a; }
template <class... T> int x24_if_constexpr(int a) { if constexpr (sizeof...(T) > 1) { return 1; } else { return a; } }
template <class... T> int x25_static_local(int a) { static const int k = sizeof...(T); thread_local int tl = sizeof...(T); return k + tl + a; }
template <class... T> int x26_pack_index(int a) { T...[0] v = 0; return v + a; }
int ua() {
  x08<int, long> o8(1); x09<int, long> o9(1);
  return x01_extern_var<int>(1) + x03_requires_param<int>(1) + x04_head_in_defarg<int>(1)
    + x05_nested_local<int>(1) + x06_nsdmi<int>(1) + x07_decltype_lambda<int>(1) + x10_attr<int>(1) + x11_stmt_only<int>(1)
    + x12_label_goto<int>(1) + x13_defarg_explicit_head<int>(1) + x14_body_explicit_head<int>(1) + x15_bind_unused<P3>(P3{1, 2, 3})
    + x16_fnptr_param<int>(1) + x17_lambda_in_lambda_capture<int>(1, 2) + x18_using_decl<int>(1) + x19_cast_new<int>(1) + x20_fold<int>(1, 2)
    + x21_trailing_lambda_ret<int>(1) + x22_lambda_noexcept_req<int>(1) + x23_local_struct_field<int>(1) + x24_if_constexpr<int>(1)
    + x25_static_local<int>(1) + x26_pack_index<int>(1);
}
}
