int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { int h(int) { return 2; } }
namespace acme { namespace d { extern "C" int cfun(); } int d::cfun() { return h(1); } }
int main() { return acme::d::cfun(); }
