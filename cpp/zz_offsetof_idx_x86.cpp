struct BA { char c; _BitInt(8) arr[4]; };
typedef int V4 __attribute__((vector_size(16)));
struct VA { char c; V4 v[3]; };
struct BW { char c; unsigned _BitInt(65) w[3]; };
struct In2 { int a; int b; }; struct OA { char c; In2 a[3]; };
static_assert(__builtin_offsetof(BA, arr[2]) == 3 && __builtin_offsetof(VA, v[2]) == 48);
static_assert(__builtin_offsetof(BW, w[2]) == 40 && __builtin_offsetof(OA, a[2].b) == 24 && __builtin_offsetof(BA, arr[0]) == 1);
