namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T, class U> struct Q {}; }
namespace legacy { template <class T> struct Q<T *, Arg<[] { return k(); }()>> { int v = 1; }; }
