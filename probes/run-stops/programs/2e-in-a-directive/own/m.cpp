namespace legacy { struct S { int v = 7; }; }
using namespace legacy;
int f(struct S s) { return s.v; }
int main() { return f({}); }
