namespace depot { struct Crate { }; template<class T> constexpr char weigh(const T&, ...) { return 0; } }
namespace depot { constexpr int measure(const depot::Crate&, int) { return 0; } }
int g() {
    struct Rack { int size = ({ struct Tray { int depth = (sizeof(weigh(depot::Crate{}, 0)) == 1 ? 7 : 50); }; Tray{}.depth; }); };
    return Rack{}.size;
}
