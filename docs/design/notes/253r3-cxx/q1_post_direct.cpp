namespace legacy { namespace a { inline int ga() { return 0; } } inline int k(); }
namespace acme { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } }
namespace legacy { inline int k() { return acme::a::gm(); } }
int main() { return legacy::k(); }
