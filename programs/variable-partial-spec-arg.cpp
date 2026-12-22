namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T, class U> inline int vt = 0; }
namespace legacy { template <class T> inline int vt<T *, Arg<[] { return k(); }()>> = 1; }
