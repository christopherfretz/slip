int h(long) { return 1; }
namespace acme { int x() { return 0; } int h(int) { return 2; } }
namespace legacy { namespace d { extern "C" int cfun(); } }
int legacy::d::cfun() { return h(1); }
int main() { return legacy::d::cfun(); }
