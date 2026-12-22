namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> int ft() { return N; } }
namespace legacy { template __attribute__((annotate("x", [] { return k(); }()))) int ft<4>(); }
