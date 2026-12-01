constexpr int combine(...) { return 1; }
namespace ext { template <class T> constexpr int combine(T) { return 0; } }
namespace legacy { enum F { fx }; } namespace acme { using ::ext::combine; struct K { int v; }; }
namespace app { int run() { return combine(legacy::fx); } }
int main() { return app::run() + acme::K{}.v; }
