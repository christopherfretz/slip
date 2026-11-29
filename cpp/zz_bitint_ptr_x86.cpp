_BitInt(8) ba[4]; constexpr _BitInt(8)* pb = ba;
typedef int V4 __attribute__((vector_size(16))); V4 va[3]; constexpr V4* pv = va;
unsigned _BitInt(65) bw[3];
static_assert(!(ba + 1 == ba + 0) && !(pb + 1 == pb) && (pb + 2) - pb == 2);
static_assert(!(va + 1 == va) && pv + 2 > pv + 1 && !(bw + 1 == bw) && (bw + 2) - bw == 2 && !(&ba[1] == &ba[0]));
