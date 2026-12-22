namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> struct Tt { template <class> struct M {}; }; }
namespace legacy { template <template <class> class T = Tt<[] { return k(); }()>::template M> int f(); }
