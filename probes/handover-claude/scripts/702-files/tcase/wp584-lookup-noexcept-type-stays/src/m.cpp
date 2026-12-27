namespace legacy { struct A {}; int f(...); }
namespace legacy { template<class T> int call(T x) { return noexcept(f(x)) ? 9 : 4; } }
namespace legacy { inline int f(A) noexcept { return 1; } }
int main() { return legacy::call(legacy::A{}); }