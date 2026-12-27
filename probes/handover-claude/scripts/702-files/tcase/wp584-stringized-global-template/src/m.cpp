#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
inline int hv(...) { return 9; }
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return look(legacy::N{3})-3; }