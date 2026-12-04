namespace legacy { namespace a { inline int ga() { return 0; } } }
namespace acme { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } inline int h() { return acme::a::gm(); } }
int u() { return acme::a::gm(); }
int main() { return acme::h() + u() + legacy::a::ga(); }
