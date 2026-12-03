// as written: Q = legacy::AL still names the staying alias: alive, keep is right (Root sets S, need(S) holds).
namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace legacy { namespace AL = ::x; }   // DEP
namespace acme { namespace Q = legacy::AL; inline int g() { return Q::v; } }
int main() { return acme::g(); }
