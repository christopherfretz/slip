#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } template<class T> int look(T t) { return hv(t); } }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return legacy::look(legacy::N{3}) - 3; }