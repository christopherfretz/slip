namespace legacy { namespace b { namespace a { inline int ka() { return 7; } } } }
namespace acme {
namespace b { namespace a { inline int gm() { return 1; } } }
namespace q { using namespace b; using namespace ::legacy::b; }
}
int main() { return acme::b::a::gm(); }
