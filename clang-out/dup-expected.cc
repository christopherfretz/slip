int x =
#define G 1 +
 G
#undef G
 0;
int y =
#define G 1 +
 G
#undef G
#define G 1 +
 G
#undef G
 0;
static_assert(1 + 1 + 0 == 2);
