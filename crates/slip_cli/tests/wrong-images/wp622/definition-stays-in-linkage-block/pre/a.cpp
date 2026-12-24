namespace legacy { namespace detail { inline constexpr int inner = 4; } }
namespace legacy { struct N { int n; }; template <class T> constexpr int hv(T) { return 9; } }
namespace legacy { template <class T> constexpr int look(T t) { return hv(t); } }
namespace legacy { extern "C" constexpr int hv(N); }
#define BODY extern "C" constexpr int hv(N a) { return a.n; }
namespace legacy { extern "C++" { using namespace detail; BODY } }
template <class T, int V = legacy::look(T{4})> int pick(int) { return 4; }
template <class T> int pick(...) { return 2; }
int main() { return pick<legacy::N>(0); }
