char f(int);
#ifdef B
#define MID long f(long);
#else
#define MID
#endif
#define G(e, mid) template <class T> auto g(T t) -> decltype(e); mid template <class T> auto g(T t) -> decltype(e) { return e; }
G(f(t), MID)
