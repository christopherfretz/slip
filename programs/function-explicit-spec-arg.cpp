namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> int ft() { return N; } }
namespace legacy { template <> inline int ft<[] { return k(); }()>() { return 1; } }
