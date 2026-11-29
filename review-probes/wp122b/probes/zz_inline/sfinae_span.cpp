char f(int);
template <class T> struct P;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
#ifdef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
template <class T> typename T::type h(T);
template <class T> int h(T*);
int use() { return h((int*)nullptr); }
