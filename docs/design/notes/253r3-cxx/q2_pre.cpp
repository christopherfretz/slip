// lemma E: two aliases of one namespace outside the root, one dead as written. Not silent.
namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }                                   // DEP
namespace legacy { namespace P { namespace B = AL; } namespace B = ::x; using namespace P; inline int g() { return B::v; } }
int main() { return legacy::g(); }
