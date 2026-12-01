int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { inline namespace v1 { extern "C" int cfun(); } int v1::cfun() { return h(1); } inline namespace v1 { int h(int) { return 2; } } }
int main() { return legacy::cfun(); }
