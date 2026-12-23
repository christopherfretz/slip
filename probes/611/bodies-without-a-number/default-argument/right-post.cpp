namespace depot { struct Crate { }; template<class T> constexpr char weigh(const T&, ...) { return 0; } }
namespace depot { constexpr int measure(const depot::Crate&, int) { return 0; } }
int g() {
    extern int count(int = [] { return (sizeof(weigh(depot::Crate{}, 0)) == 1 ? 7 : 50); }());
    return 7;
}
