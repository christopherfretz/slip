namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy {  }
namespace legacy { struct A { int v = 4; } __attribute__((aligned([] { return k(); }()))); }
