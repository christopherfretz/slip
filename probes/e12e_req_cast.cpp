void f(long);
template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <class T> requires (sizeof(T) > 0 && static_cast<void (*)(int)>(f) != nullptr) void g(T);
int u = (g(1), 0);
template <class T> requires (sizeof(T) > 0 && static_cast<void (*)(int)>(f) != nullptr) void g(T) {}
