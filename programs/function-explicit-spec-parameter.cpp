namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T> int ft(T) { return 1; } }
namespace legacy { template <> inline int ft(Arg<[] { return k(); }()>) { return 1; } }
