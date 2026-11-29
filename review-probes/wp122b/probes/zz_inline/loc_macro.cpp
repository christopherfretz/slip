char f(int);
template <class T> struct P;
#define REQ requires (sizeof(f(T())) == 1)
template <class T> REQ struct P<T*>;
#ifdef B
long f(long);
#endif
#define DEF(name) int name; template <class T> REQ struct P<T*> { int x; };
DEF(k)
