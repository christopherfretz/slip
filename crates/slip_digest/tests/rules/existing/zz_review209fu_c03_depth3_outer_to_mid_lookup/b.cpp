int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { namespace a { namespace b { extern "C" int cfun(); } int h(int) { return 2; } int b::cfun() { return h(1); } } }
int main() { return acme::a::b::cfun(); }
