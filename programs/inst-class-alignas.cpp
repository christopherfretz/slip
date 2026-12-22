namespace legacy { constexpr int k() { return 4; } }
template <int N> struct Int { using type = int; enum class Z { z }; };
template <int N> struct Arg {};
namespace legacy { template <class T> struct Q {}; }
namespace legacy { template struct __attribute__((annotate("x", [] { return k(); }()))) Q<int>; }
