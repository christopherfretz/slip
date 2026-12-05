namespace legacy { namespace a { inline int ka() { return 7; } } }          // dependency: stays
namespace P1 { namespace L = legacy::a; }                                    // owned file scope
namespace legacy {                                                           // owned: moves
namespace a { inline int gm() { return 1; } }
namespace P2 { namespace L = a; }
namespace Q { using namespace P1; using namespace P2; }
inline int h() { return Q::L::gm() + Q::L::ka(); }
}
int main() { return legacy::h(); }
