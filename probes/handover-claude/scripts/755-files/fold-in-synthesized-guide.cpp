template <class T> constexpr bool dc = true;
template <class... E> struct tuple {
  tuple() requires (dc<E> && ...);
  tuple(E...);
};
using A = decltype(tuple());
namespace legacy { struct S { int n = 3; }; }
int main() { legacy::S s; return s.n; }
