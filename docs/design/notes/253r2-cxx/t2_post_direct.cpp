namespace legacy { namespace a { inline int ka() { return 7; } } }
namespace acme {
namespace a { inline int gm() { return 1; } }
namespace P { namespace a = ::legacy::a; }
using namespace P;
inline int h() { return acme::a::gm(); }
}
int main() { return acme::h(); }
