namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T> struct A {}; }
namespace legacy { template <class T> struct alignas([] { return k(); }()) A<T *> { T v; }; }
