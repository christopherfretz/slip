int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" int cfun(); } int d::cfun() { auto l = [](auto v) { return h(v); }; return l(1); } int h(int) { return 2; } }
int main() { return legacy::d::cfun(); }
