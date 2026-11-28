// A macro spelling legacy:: in an owned header, expanded in owned code (referent moves) and in
// read-only code (referent is the dependency's, stays). §9.2: the body token disagrees across
// expansions -> refuse(macro_body), grouped per macro. Right: editing the body would retarget the
// read-only expansion. The owned expansion can be fixed only by hand (pass the root as argument).
#define QUAL(x) legacy::x
namespace legacy { constexpr int dep = 1; }                     // dependency (read-only header)
constexpr int ro_user() { return QUAL(dep); }                   // read-only file's expansion
#ifdef POST
namespace acme { constexpr int mine = 2; }
constexpr int owned_user() { return acme::mine; }               // the hand repair
#else
namespace legacy { constexpr int mine = 2; }
constexpr int owned_user() { return QUAL(mine); }               // owned file's expansion
#endif
static_assert(ro_user() + owned_user() == 3);
int main() {}
