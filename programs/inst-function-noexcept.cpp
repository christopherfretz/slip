namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> int ft() noexcept(N == 4) { return N; } }
namespace legacy { template int ft<4>() noexcept([] { return k(); }() == 4); }
