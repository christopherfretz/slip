void f(int);
#ifdef B
void f(long);
#endif
template <class T> int g(T, void (*)(int) = f);
int u = g(1);
template <class T> int g(T, void (*p)(int)) { return p != nullptr; }
