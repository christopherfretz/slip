#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
struct Any { template<class T> Any(T) {} };
inline int operator+(Any, Any) { return 9; }
template<class T> int look(T t) { return t + t; }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int operator+(N a, N) { return a.n; } })
int main() { return look(legacy::N{3})-3; }