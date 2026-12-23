#define B(N) namespace legacy { } int N::f() { return 3; }
namespace legacy { int f(); }
B(legacy)

//

namespace legacy { int g() { return 4; } }
int main() { return legacy::f() + legacy::g(); }
