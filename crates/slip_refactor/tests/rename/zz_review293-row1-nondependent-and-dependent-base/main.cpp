namespace n {
struct B { static void f(int); };
template <class T> struct D : B, T { void m(T x) { f(x); } };
}
