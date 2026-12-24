namespace std { template <class T> struct tuple_size; template <decltype(sizeof 0) I, class T> struct tuple_element; }
namespace legacy { struct P { int a, b; }; template <int I> int get(const P &p) { return I ? p.b : p.a; } }
template <> struct std::tuple_size<legacy::P> { static const int value = 2; };
template <decltype(sizeof 0) I> struct std::tuple_element<I, legacy::P> { using type = int; };
namespace legacy { auto [x, y] = P{3, 4}; }
int main() { return legacy::x + legacy::y; }
