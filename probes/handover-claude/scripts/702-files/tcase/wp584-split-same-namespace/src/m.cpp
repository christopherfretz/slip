#define OPEN namespace legacy
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } template<class T> int look(T t) { return hv(t); } }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return legacy::look(legacy::N{3}) - 3; }