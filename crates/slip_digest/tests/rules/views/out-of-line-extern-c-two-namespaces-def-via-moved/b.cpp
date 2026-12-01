namespace acme { namespace e { extern "C" int cfun(); int h() { return 2; } } }
namespace acme { namespace d { extern "C" int cfun(); int h() { return 3; } } }
namespace acme { int d::cfun() { return h(); } }
int main() { return acme::d::cfun(); }
