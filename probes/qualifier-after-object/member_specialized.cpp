namespace legacy { struct B { int m() { return 4; } }; }
struct OB { int m() { return 50; } };
struct Other : legacy::B, OB { struct legacy { typedef OB B; }; };
template <class T> struct C {
  struct M : legacy::B {};
  struct H { M *p; };
  int g(H &h) { return h.p->legacy::B::m(); }
};
template <> struct C<int>::H { Other *p; };
int main() { C<int>::H h; Other o; h.p = &o; C<int> c; return c.g(h); }
