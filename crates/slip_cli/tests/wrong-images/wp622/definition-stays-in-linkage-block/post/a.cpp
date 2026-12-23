namespace legacy { namespace detail { inline constexpr int inner = 4; } }
namespace acme { struct N { int n; }; template <class T> constexpr int hv(T) { return 9; } }
namespace acme { template <class T> constexpr int look(T t) { return hv(t); } }
namespace acme { extern "C" constexpr int hv(N); }
#define BODY extern "C" constexpr int hv(acme::N a) { return a.n; }
namespace legacy { extern "C++" { using namespace detail; BODY } }
template <class T, int V = acme::look(T{4})> int pick(int) { return 4; }
template <class T> int pick(...) { return 2; }
int main() { return pick<acme::N>(0); }
