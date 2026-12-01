int h(int) { return 1; }
namespace other { int h(long) { return 2; } }
namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" int cfun(); } }
namespace legacy { using namespace other; int d::cfun() { return h(1L); } }
int main() { return legacy::d::cfun(); }
