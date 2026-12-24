namespace acme {
struct B { int m() { return 4; } };
struct OB { int m() { return 50; } };
}
struct Hides : acme::OB {
  struct legacy { typedef ::acme::OB B; };
};
template <class T> struct C : T, ::acme::B {
  struct H { C *p; };
  int g() {
    H h{this};
    return h.p->acme::B::m();
  }
};
int main() { return C<Hides>{}.g(); }
