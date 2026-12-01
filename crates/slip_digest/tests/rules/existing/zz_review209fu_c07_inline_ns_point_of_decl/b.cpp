int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { inline namespace v1 { extern "C" int cfun(); int h(int) { return 2; } } int v1::cfun() { return h(1); } }
int main() { return acme::cfun(); }
