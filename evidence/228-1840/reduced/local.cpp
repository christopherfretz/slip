template<class T> int parse(T x) {
  struct Guard { Guard() {} ~Guard() {} } g;
  struct Check { static int run(T n) { return n; } };
  return Check::run(x);
}
int n = parse(2);
