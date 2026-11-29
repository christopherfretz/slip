namespace lib { struct X {}; char make(long);
#ifdef B
int make(X);
#endif
}
lib::X x;
long make(lib::X);
template <class T> void g1(T) noexcept(true) {}
template void g1<int>(int) noexcept(sizeof(lib::make(1L)) >= 1);
template <class T> struct G6 { void f() noexcept(true) {} };
template void G6<int>::f() noexcept(sizeof(::make(x)) >= 1);
template <class T> int h(T t) noexcept(noexcept(lib::make(t)));
template <class T> int h(T t) noexcept(noexcept(lib::make(t))) { return 0; }
int u = h(1);
