namespace other { int y() { return 1; } }
namespace acme {
  int h() { return 3; }
  namespace inner {
    int g() { return 2; }
    template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
  }
}
int u() { return other::y() + acme::h() + acme::inner::g(); }
