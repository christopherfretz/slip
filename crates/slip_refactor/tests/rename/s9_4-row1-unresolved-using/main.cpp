namespace n {
void f(int);
template <class T> void m(T x) { using T::f; f(x); }
}
