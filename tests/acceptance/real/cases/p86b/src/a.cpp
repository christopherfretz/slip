// p86b: control for p86: extra.h is included BEFORE the header, so the directive is not nominated (one candidate).
#include "extra.h"
#include "h.h"
int main() { legacy::vend::Extra x; return legacy::proj::hdr::g() - 1 + x.n; }
