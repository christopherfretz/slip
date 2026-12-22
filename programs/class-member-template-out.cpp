namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <int N> struct Q { template <class T> struct R; }; }
namespace legacy { template <> template <class T> struct Q<[] { return k(); }()>::R { T v; }; }
