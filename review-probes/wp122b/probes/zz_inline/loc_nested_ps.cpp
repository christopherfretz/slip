char f(int);
template <class U> struct O {
  template <class T> struct P;
  template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
};
#ifdef B
long f(long);
#endif
template <class U> template <class T> requires (sizeof(f(T())) == 1) struct O<U>::P<T*> { int x; };
O<int> o;
