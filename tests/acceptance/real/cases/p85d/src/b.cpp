#include "traits.h"
#include "h.h"
int main() { legacy::proj::hdr::Result<int> r; return r.e + legacy::vend::data::Codec<int>::size() - 4; }
