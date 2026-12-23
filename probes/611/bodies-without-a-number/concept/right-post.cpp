namespace depot { struct Crate { }; template<class T> constexpr char weigh(const T&, ...) { return 0; } }
namespace depot { constexpr int measure(const depot::Crate&, int) { return 0; } }
template<class T> concept Light = [] { return (sizeof(weigh(depot::Crate{}, 0)) == 1 ? 7 : 50); }() == 7;
int g() { return Light<int> ? 7 : 50; }
