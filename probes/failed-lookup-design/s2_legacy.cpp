extern "C" [[gnu::weak]] int probe();
template <class T> struct K { friend int probe() { return 1; } };
template <class...> struct V { using type = void; };
namespace acme { int hit(const K<int> &); }
namespace legacy { struct E { int v; }; }
int hit(...);
template <class R, class = void> struct Yb { };
template <class R> struct Yb<R, typename V<decltype(hit(R()))>::type> { };
template <class R> struct W2 : Yb<R> { using type = void; };
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename W2<decltype(miss(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
int run() { return f(legacy::E{}); }
namespace legacy { E miss(E); }
int main() { int (*volatile p)() = probe; return p ? 50 : run(); }
