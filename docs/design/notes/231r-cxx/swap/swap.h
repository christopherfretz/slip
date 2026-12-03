// Limit L-set: rows keyed by a template (an alias template, a default template argument, a
// constraint) are one set per template, not one per substitution. Two uses whose resolutions
// swap leave the set equal. Rules: relocate n1::A => n2 ; relocate n2::B => n1 (f stays).
struct Base0 {};
#ifdef PROOF
#define R1 char
#define R2 long
#else
#define R1 int
#define R2 int
#endif
template <class T> T mk();
