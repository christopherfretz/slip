// std: c++20
struct Logic {
  bool v;
};

Logic operator&&(Logic a, Logic b) { return {a.v && b.v}; }

struct Num {
  int v;
  bool operator==(const Num& o) const { return v == o.v; }
};

void check(Logic la, Logic lb, bool ba, bool bb, Num na, Num nb, int ia, int ib) {
  Logic r1 = la && lb;
  bool r2 = ba && bb;
  bool r3 = na == nb;
  bool r4 = na != nb;
  bool r5 = ia == ib;
  bool r6 = !ba;
  (void)r1;
  (void)r2;
  (void)r3;
  (void)r4;
  (void)r5;
  (void)r6;
}
