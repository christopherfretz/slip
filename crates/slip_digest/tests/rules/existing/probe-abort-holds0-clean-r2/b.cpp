namespace acme {
  int x() { return 1; }
  int g() { return 2; }
  template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
}
namespace modern { int m() { return 4; } }
namespace r2_user { using namespace modern; }
