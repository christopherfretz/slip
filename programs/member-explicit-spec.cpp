namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy {  }
namespace legacy { struct A { template <int N> struct Q {}; template <> struct Q<[] { return k(); }()> { int v; }; }; }
