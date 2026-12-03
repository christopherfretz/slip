namespace legacy { namespace a { inline int ka() { return 7; } } }          // dependency: stays
namespace legacy {                                                           // owned: moves
namespace a { inline int gm() { return 1; } }
namespace P { namespace a = ::legacy::a; }
using namespace P;
inline int h() { return a::gm(); }
}
int main() { return legacy::h(); }
