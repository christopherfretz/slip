namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy {  }
namespace legacy { template <class T> struct G { G(int, T); }; template <class T> G(Arg<[] { return k(); }()>, T) -> G<T>; }
