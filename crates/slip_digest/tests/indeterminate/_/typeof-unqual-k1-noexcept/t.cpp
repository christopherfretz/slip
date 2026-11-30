#include "side.h"
// WP-106 fix round 3 (SF-C, the re-check's r07, mutant Y43): K1 in a
// non-dependent noexcept expression, which the lost-sugar scan reads.
void nx() noexcept(__is_same(__typeof_unqual__(_Atomic int), int));
