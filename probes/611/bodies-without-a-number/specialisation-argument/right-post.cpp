namespace depot { struct Crate { }; template<class T> constexpr char weigh(const T&, ...) { return 0; } }
namespace depot { constexpr int measure(const depot::Crate&, int) { return 0; } }
template<class T, int N> struct Rack { static constexpr int size = 50; };
template<class T> struct Rack<T, [] { return (sizeof(weigh(depot::Crate{}, 0)) == 1 ? 7 : 50); }()> { static constexpr int size = 7; };
int g() { return Rack<int, 7>::size; }
