namespace n {
struct S { void f(int); void f(double); };
template <class T> struct D : S { void m(T x) { this->f(x); } };
}
