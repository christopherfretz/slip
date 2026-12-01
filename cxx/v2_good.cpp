namespace legacy { struct P { int a, b; }; } namespace acme { struct K { int v; }; }
namespace ext { template <int I> int get(const legacy::P &p) { return I ? p.b : p.a; } }
namespace std { template <class T> struct tuple_size; template <int I, class T> struct tuple_element;
  template <> struct tuple_size<legacy::P> { static const int value = 2; };
  template <int I> struct tuple_element<I, legacy::P> { using type = int; }; }
namespace legacy { using ::ext::get; }
int main() { auto [x, y] = legacy::P{0, 7}; return x + (y == 7 ? 0 : 1) + acme::K{}.v; }
