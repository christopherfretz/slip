namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> inline int vt = N; }
namespace legacy { template <> inline int vt<[] { return k(); }()> = 1; }
