namespace lib { int foo(int,int);
template <class... X> struct list {};
struct K { };
template <class... T> int p01_nested(int a, void (*cb)(void (*)(T...)) = nullptr) { return foo(a, 2); }
template <class... T> int p02_array(int a, int (*arr[2])(T...) = nullptr) { return foo(a, 2); }
template <class... T> int p03_memptr(int a, void (K::*pm)(T...) = nullptr) { return foo(a, 2); }
template <class... T> int p04_ref(int a, void (&r)(T...)) { return foo(a, 2); }
template <class... T> int p05_targ(int a, list<void(T...)> x = {}) { return foo(a, 2); }
template <class... T> auto p06_trailing(int a) -> void (*)(T...) { foo(a, 2); return nullptr; }
template <class... T> int p07_body_nested(int a) { void (*cb)(void (*)(T... p)) = nullptr; (void)cb; return foo(a, 2); }
template <class... T> int p08_named_inner(int a, void (*cb)(T... inner) = nullptr) { return foo(a, 2); }
template <class... T> int p09_fn_param(int a, void cb(T...)) { return foo(a, 2); }
template <class... T> int p10_defarg_cast(int a, int d = int(sizeof(void (*)(T...)))) { return foo(a, 2); }
template <class... T> int p11_lambda_param(int a) { return [](int x, void (*cb)(T...)) { return foo(x, 2); }(a, nullptr); }
template <class... T> int p12_noexcept_proto(int a, void (*cb)() noexcept(sizeof...(T) > 0) = nullptr) { return foo(a, 2); }
template <class... T> struct PC { void (*field)(T...) = nullptr; int plain(int a) { return foo(a, 2); } int m(int a, void (*cb)(T...) = nullptr) { return foo(a, 2); } };
void sink(int); void sink(int, long);
}
int ua() { return lib::p01_nested<int, long>(1) + lib::p02_array<int, long>(1) + lib::p03_memptr<int, long>(1) + lib::p04_ref<int, long>(1, lib::sink) + lib::p05_targ<int, long>(1)
  + (lib::p06_trailing<int, long>(1), 0) + lib::p07_body_nested<int, long>(1) + lib::p08_named_inner<int, long>(1) + lib::p09_fn_param<int, long>(1, lib::sink) + lib::p10_defarg_cast<int, long>(1)
  + lib::p11_lambda_param<int, long>(1) + lib::p12_noexcept_proto<int, long>(1) + lib::PC<int, long>().plain(1) + lib::PC<int, long>().m(1); }
