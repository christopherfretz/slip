namespace legacy { namespace a { inline int ga() { return 0; } } }
namespace legacy { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } inline int h() { return a::gm(); } }
int u() { return legacy::a::gm(); }
int main() { return legacy::h() + u() + legacy::a::ga(); }
