char f(int);
#ifdef B
long f(long);
#endif
template <class T> struct S { static constexpr int v = sizeof(f(1)) + sizeof(T); int m() { return sizeof(f(1)); } };
int use() { return S<int>::v + S<long>::v + S<int>().m(); }
