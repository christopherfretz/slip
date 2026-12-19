namespace n {
void f(int);
void f(double);
template <class T> void take(T, void (*)(int));
template <class T> void t(T x) { take(x, f); }
}
