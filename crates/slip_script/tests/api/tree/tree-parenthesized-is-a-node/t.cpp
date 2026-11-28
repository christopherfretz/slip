int f(int);

void test_parens() {
  int a = (1);
  int b = ((1 + 2));
  int c = (f)(3);
  (void)a;
  (void)b;
  (void)c;
}
