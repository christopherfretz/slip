int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { namespace d { struct S; extern "C" int cf(S*); struct S { friend int cf(S*); }; } int d::cf(d::S*) { return h(1); } int h(int) { return 2; } }
int main() { return legacy::d::cf(nullptr); }
