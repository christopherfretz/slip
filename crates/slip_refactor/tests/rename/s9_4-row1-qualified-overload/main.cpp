namespace n {
void f(int);
void f(double);
template <class T> void t(T x) { n::f(x); T::f(x); }
}
