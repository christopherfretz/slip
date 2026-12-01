namespace legacy { namespace d { extern "C" int cfun(); int h() { return 3; } } }
namespace acme { namespace e { extern "C" int cfun(); int h() { return 2; } } }
namespace acme { int e::cfun() { return h(); } }
int main() { return acme::e::cfun(); }
