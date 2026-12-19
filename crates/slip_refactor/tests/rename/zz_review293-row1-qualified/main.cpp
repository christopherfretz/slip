namespace n {
void f(int);
template <class T> void t(T x) { n::f(x); T::f(x); }
}
