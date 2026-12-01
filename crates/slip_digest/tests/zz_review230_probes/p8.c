int p8_fn(void) { return 1; }
int p8_var = 2;
const int p8_const = 3;
static int p8_static = 4;
int p8_use(void) { extern int p8_blk; return p8_blk + p8_static; }
int p8_blk = 5;
