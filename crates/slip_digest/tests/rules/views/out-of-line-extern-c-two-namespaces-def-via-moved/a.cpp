namespace acme { namespace e { extern "C" int cfun(); int h() { return 2; } } }
namespace legacy { namespace d { extern "C" int cfun(); int h() { return 3; } } }
namespace legacy { int d::cfun() { return h(); } }
int main() { return legacy::d::cfun(); }
