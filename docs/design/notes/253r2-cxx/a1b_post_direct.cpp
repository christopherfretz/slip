namespace legacy { namespace a { inline int ga() { return 0; } } }
namespace acme { namespace a { inline int gm() { return 1; } } namespace L = a; namespace L2 = ::acme::L; }
int u() { return legacy::a::ga(); }
