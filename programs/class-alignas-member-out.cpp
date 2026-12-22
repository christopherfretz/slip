namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { struct O { struct I; }; }
namespace legacy { struct alignas([] { return k(); }()) O::I { int v; }; }
