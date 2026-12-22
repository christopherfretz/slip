namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T, int N> concept Cn = N == 4; }
namespace legacy { template <Cn<[] { return k(); }()> T> int f(T); }
