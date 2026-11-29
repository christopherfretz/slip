char f(int);
template <class T> struct P { static constexpr int v = 0; };
#ifdef B
#define MID long f(long);
#else
#define MID
#endif
#define PS(e, mid) template <class T> requires (e) struct P<T*>; mid template <class T> requires (e) struct P<T*> { static constexpr int v = 1; };
PS(sizeof(f(T())) == 1, MID)
int use() { return P<long*>::v; }
