namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 9; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }