char f(int);
template <class T> struct P { static constexpr int v = 0; };
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
#ifdef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { static constexpr int v = 1; };
static_assert(P<long*>::v == 1);
