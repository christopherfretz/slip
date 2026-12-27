#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
inline int hv(...) { return 9; }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return hv(legacy::N{3})-3; }