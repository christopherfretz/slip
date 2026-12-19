namespace n {
struct B { static void f(int); static void f(double); };
template <class T> struct D : B, T { void m(T x) { f(x); } };
}
