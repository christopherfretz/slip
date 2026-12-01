int h(int) { return 1; }
namespace other { int h(long) { return 2; } }
namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" int cfun(); } }
namespace acme { int d::cfun() { return h(1L); } }
namespace acme { using namespace other; }
int main() { return acme::d::cfun(); }
