int h(long) { return 1; }
namespace acme { int x() { return 0; } int h(int) { return 2; } }
namespace acme { namespace v2 { namespace d { extern "C" int cfun(); } } int v2::d::cfun() { return h(1); } }
int main() { return acme::v2::d::cfun(); }
