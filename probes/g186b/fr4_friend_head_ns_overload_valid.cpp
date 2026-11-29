void f(long);
#ifdef B
void f(int);
#endif
template <class T> struct O {
  template <class U> requires requires(U u) { f(u); } struct In;
  template <class W> struct S {
    template <class U> requires requires(U u) { f(u); } friend struct In;
  };
};
O<int>::S<char> inst;
