namespace depot { struct Crate { }; template<class T> constexpr char weigh(const T&, ...) { return 0; } }
namespace depot { constexpr int measure(const depot::Crate&, int) { return 0; } }
template<int N> struct Rack { static constexpr int size = N; };
template<class T> int count() { Rack<[] { return (sizeof(weigh(depot::Crate{}, 0)) == 1 ? 7 : 50); }()> r; return r.size; }
int g() { return count<int>(); }
