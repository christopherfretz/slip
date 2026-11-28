namespace other { int y() { return 1; } }
namespace acme {
  namespace inner {
    template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
  }
}
namespace modern { int m() { return 4; } }
namespace r2_user { using namespace modern; }
