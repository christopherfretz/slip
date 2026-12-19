namespace n {
void f(int);
template <class T> struct D : T { using T::f; void m(T x) { f(x); } };
}
