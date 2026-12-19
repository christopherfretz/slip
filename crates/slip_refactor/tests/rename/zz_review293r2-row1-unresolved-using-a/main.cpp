namespace n {
template <class T> struct D : T { void f(int); using T::f; void m(T x) { f(x); } };
}
