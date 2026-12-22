namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy {  }
namespace legacy { inline int f() { enum E : Int<[] { return k(); }()>::type { e }; return e; } }
