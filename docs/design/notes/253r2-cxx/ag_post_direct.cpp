namespace legacy { namespace a { inline int ka() { return 7; } } }
namespace P1 { namespace L = legacy::a; }
namespace acme {
namespace a { inline int gm() { return 1; } }
namespace P2 { namespace L = a; }
namespace Q { using namespace P1; using namespace P2; }
inline int h() { return acme::a::gm() + legacy::a::ka(); }
}
int main() { return acme::h(); }
