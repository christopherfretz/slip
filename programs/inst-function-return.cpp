namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T> T ft() { return {}; } }
namespace legacy { template Arg<[] { return k(); }()> ft(); }
