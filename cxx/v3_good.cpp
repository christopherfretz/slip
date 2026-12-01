namespace legacy { struct R { int a[2]; }; } namespace acme { struct K { int v; }; }
namespace ext { inline int *begin(legacy::R &r) { return r.a; } inline int *end(legacy::R &r) { return r.a + 2; } }
namespace legacy { using ::ext::begin; using ::ext::end; }
int main() { legacy::R r{{3, 4}}; int s = 0; for (int v : r) s += v; return (s == 7 ? 0 : 1) + acme::K{}.v; }
