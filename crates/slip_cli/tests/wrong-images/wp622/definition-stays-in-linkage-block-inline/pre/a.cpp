namespace legacy { namespace detail { inline constexpr int inner = 4; } }
namespace legacy { struct N { int n; }; template <class T> inline int hv(T) { return 9; } }
namespace legacy { template <class T> inline int look(T t) { return hv(t); } }
namespace legacy { extern "C" inline int hv(N); }
#define BODY extern "C" inline int hv(N a) { return a.n; }
namespace legacy { extern "C++" { using namespace detail; BODY } }
int main() { return legacy::look(legacy::N{4}); }
