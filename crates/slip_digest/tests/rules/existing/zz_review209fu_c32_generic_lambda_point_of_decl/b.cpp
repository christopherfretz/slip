int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" int cfun(); } int h(int) { return 2; } int d::cfun() { auto l = [](auto v) { return h(v); }; return l(1); } }
int main() { return acme::d::cfun(); }
