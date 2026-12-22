namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> struct Q { struct I { int v = N; }; }; }
namespace legacy { template struct Q<[] { return k(); }()>::I; }
