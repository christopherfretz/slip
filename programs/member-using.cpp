namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy {  }
namespace legacy { struct B1 { using type = int; }; struct A { using T = Int<[] { return k(); }()>::type; }; }
