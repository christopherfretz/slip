char f(int);
struct N {
  template <class T> struct P;
  template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
};
#ifdef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct N::P<T*> { int x; };
