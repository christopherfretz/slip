int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { namespace a { namespace b { extern "C" int cfun(); } } int a::b::cfun() { return h(1); } namespace a { int h(int) { return 2; } } }
int main() { return legacy::a::b::cfun(); }
