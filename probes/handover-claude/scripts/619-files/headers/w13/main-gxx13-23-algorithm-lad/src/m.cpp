#include <algorithm>
namespace legacy { struct S { int a; int b; }; }
int sum(legacy::S s) { return s.a + s.b; }
int main() { return sum({3, 4}); }
