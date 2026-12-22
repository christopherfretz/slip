namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { struct O { enum class E : int; }; }
namespace legacy { enum class O::E : Int<[] { return k(); }()>::type { e = 4 }; }
