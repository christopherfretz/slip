namespace depot { struct Crate { }; template<class T> constexpr char weigh(const T&, ...) { return 0; } }
namespace depot { constexpr int measure(const depot::Crate&, int) { return 0; } }
template<class T> int count(T) { return 50; }
template<class T> requires ([] { return (sizeof(weigh(depot::Crate{}, 0)) == 1 ? 7 : 50); }() == 7) int count(T) { return 7; }
int g() { return count(0); }
