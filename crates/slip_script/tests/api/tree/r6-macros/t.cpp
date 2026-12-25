#define ID(x) x
#define ADD(x) (1 + x)
#define NEG(x) - x
#define TWO 2
int f(int a) {
  a = ID(a + 3);
  a = ADD(a * 4);
  a = NEG(a) + TWO;
  a = 5 + ID(6;)
  return ID(f)(a);
}
