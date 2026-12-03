namespace legacy { namespace b { namespace a { inline int ka() { return 7; } } } }   // dependency: stays
namespace legacy {                                                                    // owned: moves
namespace b { namespace a { inline int gm() { return 1; } } }
namespace q { using namespace b; using namespace ::legacy::b; inline int h() { return a::gm(); } }
}
int main() { return legacy::q::h(); }
