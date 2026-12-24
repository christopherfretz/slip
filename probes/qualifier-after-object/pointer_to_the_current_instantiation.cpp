namespace legacy { struct B { int m() { return 4; } }; }
struct Hide { int m() { return 50; } };
struct Other : legacy::B { struct legacy { struct B2 { }; using B = ::Hide; }; };
struct OtherX : legacy::B, Hide { struct legacy { using B = Hide; }; };
template <class T> struct C : legacy::B {
  struct H { C *p; };
  int f(H h) { return h.p->legacy::B::m(); }
};
template <> struct C<int>::H { OtherX *p; };

int main() { OtherX o; C<int>::H h{&o}; C<int> c; return c.f(h); }
