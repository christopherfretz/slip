namespace n {
struct S { void f(int); };
void f(int);
template <class T> void t(T x) { x.f(1); f(x); }
}
