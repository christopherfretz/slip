namespace acme {
  int x() { return 1; }
  int h() { return 3; }
  namespace inner {
    int g() { return 2; }
    template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
  }
}
int u() { return acme::x() + acme::h(); }
