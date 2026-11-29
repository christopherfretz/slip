#define WRAP(x) (1 + f(x))
int f(int x);
int g(int a) {
  int r = WRAP(a);
  int s = f(a
#ifdef UNSET
            + 1
#endif
  );
  return r + s;
}
