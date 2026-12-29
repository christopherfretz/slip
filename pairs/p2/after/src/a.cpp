#include "lib.h"
namespace acme { namespace proj {
struct Rec { int v; };
struct It { explicit It(char* p) : q(reinterpret_cast<acme::proj::
                                         Rec*>(p)) {} Rec* q; };
int use(char* p) { It i(p); return i.q->v; }
} }
int main() { char b[8] = {}; return acme::proj::use(b); }
