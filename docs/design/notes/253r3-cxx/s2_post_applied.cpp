// the declarator's own proposal applied (spell_out x); `v` kept: right.
namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }   // DEP
namespace acme { using x::v; inline int g() { return v; } }
int main() { return acme::g(); }
