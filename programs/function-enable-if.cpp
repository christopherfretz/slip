namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy {  }
namespace legacy { int f(int) __attribute__((enable_if([] { return k(); }() == 4, "no"))); }
