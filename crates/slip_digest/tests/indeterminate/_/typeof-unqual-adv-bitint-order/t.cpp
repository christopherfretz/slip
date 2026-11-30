#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 6 / WA1: shared DependentBitInt ProfileId order):
// When the first unit writes _BitInt(8 + __is_same(__typeof_unqual__(T), int)) and
// a second unit writes _BitInt(8 + __is_same(T, int)), Kiln merges both into one
// ProfileId (WP-3736) and profile_lost_sugar conservatively refuses both units
// independent of unit walk order.
template <class T> void b1(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));
template <class T> void b2(T, _BitInt(8 + __is_same(T, int)));
