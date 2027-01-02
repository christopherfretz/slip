// p86 (the order of a directive's forms): a.cpp opens acme::vend (extra.h moves) only AFTER the header with the
// relative directive, yet counts as having it, so the forms start with ::acme::vend; b.cpp sees only legacy::vend.
#include "h.h"
#include "extra.h"
int main() { legacy::vend::Extra x; return legacy::proj::hdr::g() - 1 + x.n; }
