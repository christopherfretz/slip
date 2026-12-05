// std: c++20
struct Logic {
  bool v;
};

Logic operator&&(Logic a, Logic b) { return {a.v && b.v}; }

struct Num {
  int v;
  bool operator==(const Num& o) const { return v == o.v; }
};

struct Rel {
  int v;
  bool operator!=(const Rel& o) const { return v != o.v; }
};

struct Vec {
  int data[4];
  int operator[](int i) const { return data[i]; }
};

struct Q {
  int v;
};

struct Ptr {
  Q* q;
  Q* operator->() const { return q; }
};

void check(Logic la, Logic lb, bool ba, bool bb, Num na, Num nb, Rel ra, Rel rb,
           int ia, int ib, Vec vec, Ptr p, Q* qp) {
  Logic r1 = la && lb;
  bool r2 = ba && bb;
  bool r3 = na == nb;
  bool r4 = na != nb;
  bool r5 = ra != rb;
  bool r6 = ia == ib;
  bool r7 = !ba;
  int r8 = vec[1];
  int r9 = p->v + qp->v;
  (void)r1;
  (void)r2;
  (void)r3;
  (void)r4;
  (void)r5;
  (void)r6;
  (void)r7;
  (void)r8;
  (void)r9;
}
