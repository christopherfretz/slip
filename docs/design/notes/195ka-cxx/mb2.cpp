// A body token is one text for every expansion: two expansions can want two spellings.
//   #define MK(T) legacy::T          used as MK(S) (S stays) and MK(M) (M moves)  -> crossing/mixed, never an edit
//   #define UNREACH() ::legacy::die() one spelling, every expansion finds the same declaration -> unanimous
namespace legacy { struct S {}; }
namespace acme { struct M {}; [[noreturn]] inline void die() { throw 0; } }
#ifdef EDIT_ROOT
#define MK(T) acme::T
#else
#define MK(T) legacy::T
#endif
#define UNREACH() ::acme::die()
MK(S) s; MK(M) m;
int main() { UNREACH(); }
