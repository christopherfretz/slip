namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T> auto ft() -> T { return {}; } }
namespace legacy { template auto ft() -> Arg<[] { return k(); }()>; }
