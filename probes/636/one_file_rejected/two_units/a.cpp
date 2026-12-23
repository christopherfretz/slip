#define B(N) namespace legacy { } int N::f() { return 3; }
namespace legacy { int f(); }
B(legacy)
