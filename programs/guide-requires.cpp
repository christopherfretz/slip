namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> struct G { template <class T> G(T); }; }
namespace legacy { template <class T> requires ([] { return k(); }() == 4) G(T) -> G<4>; }
