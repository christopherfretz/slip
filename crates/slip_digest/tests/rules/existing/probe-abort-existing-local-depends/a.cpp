namespace other { static int s() { return 1; } }
namespace legacy {
  int g() { return 2; }
  template <class T> static auto f(T t) -> decltype([] { return 1; }(), t.size());
}
int u() { return other::s() + legacy::g(); }
