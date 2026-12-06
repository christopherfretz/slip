template<class T, class, class> struct M { static constexpr int v = 1; };
template<class T> struct M<T, typename T::a, typename T::b> { static constexpr int v = 2; };
namespace acme { struct X { using a = int; using b = long; }; int use() { return M<X, int, int>::v; } }
int main() { return acme::use(); }
