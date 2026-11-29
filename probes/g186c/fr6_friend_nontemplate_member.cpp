void f(long);
#ifdef B
void f(int);
#endif
struct O {
  template <class U> requires requires(U u) { f(u); } struct In;
  struct S {
    template <class U> requires requires(U u) { f(u); } friend struct In;
  };
};
