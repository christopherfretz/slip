namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> struct Q { template <int M> struct R { int v = M; }; }; }
namespace legacy { template <> template <> struct Q<[] { return k(); }()>::R<3> { int v = 1; }; }
