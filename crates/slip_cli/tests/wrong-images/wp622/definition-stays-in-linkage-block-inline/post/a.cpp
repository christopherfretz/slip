namespace legacy { namespace detail { inline constexpr int inner = 4; } }
namespace acme { struct N { int n; }; template <class T> inline int hv(T) { return 9; } }
namespace acme { template <class T> inline int look(T t) { return hv(t); } }
namespace acme { extern "C" inline int hv(N); }
#define BODY extern "C" inline int hv(acme::N a) { return a.n; }
namespace legacy { extern "C++" { using namespace detail; BODY } }
int main() { return acme::look(acme::N{4}); }
