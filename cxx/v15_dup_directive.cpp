namespace legacy { struct S { int v; }; constexpr int f(int x) { return x; } constexpr bool operator!=(S a, S b) { return a.v != b.v; } }
using namespace legacy;
using namespace legacy;
int g() { return f(1) + (S{1} != S{2}); }
int main() { return g() == 2 ? 0 : 1; }
