namespace depot { struct Crate { }; template<class T> constexpr char weigh(const T&, ...) { return 0; } }
namespace depot { constexpr int measure(const depot::Crate&, int) { return 0; } }
template<class T> struct Rack { consteval { constexpr int depth = sizeof(T) * 0 + (sizeof(weigh(depot::Crate{}, 0)) == 1 ? 7 : 50); static_assert(depth > 0); } };
Rack<int> rack;
int g() { return 7; }
