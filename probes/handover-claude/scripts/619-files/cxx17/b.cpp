struct F;
template <class U, int = sizeof(U)> constexpr bool has(int) { return true; }
template <class U> constexpr bool has(...) { return false; }
template <class, class U> struct id { using t = U; };
template <class T> struct K { enum : bool { v = has<typename id<T, F>::t>(0) }; };
namespace acme { int hit(const K<int> &); }
template <class T> auto g(T t, int) -> decltype(T::nope + hit(t));
template <class T> int g(T, long);
namespace legacy { struct E { int v; }; }
static_assert(sizeof(g(legacy::E{}, 1)) == 4);
struct F { int a; };
int main() { return K<int>::v ? 7 : 50; }
