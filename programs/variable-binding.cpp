namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { struct P2 { int a, b; }; }
namespace legacy { auto [ba, bb] = P2{[] { return k(); }(), 1}; }
