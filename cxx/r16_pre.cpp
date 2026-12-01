template <class T> constexpr int combine(T) { return 1; }
namespace ext { constexpr int combine(double) { return 0; } }
namespace legacy { using ::ext::combine; struct H { int v = combine(1.0); }; struct K { int v; }; }
int main() { return legacy::H{}.v + legacy::K{}.v; }
