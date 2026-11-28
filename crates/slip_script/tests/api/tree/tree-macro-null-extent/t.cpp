#define ADD_ONE(x) ((x) + 1)
#define PARTIAL_PLUS a +

int macro_user(int a) {
  int r1 = ADD_ONE(a);
  int r2 = PARTIAL_PLUS 2;
  return r1 + r2;
}
