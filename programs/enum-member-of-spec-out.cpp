namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> struct Q { enum class E : int; }; }
namespace legacy { template <> enum class Q<[] { return k(); }()>::E : int { e }; }
