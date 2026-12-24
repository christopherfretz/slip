namespace acme {
struct B { int m() { return 1; } };
struct OB { int m() { return 2; } };
typedef B Base;
}
struct Hides {
  struct acme { typedef ::acme::OB Base; };
};
template <class T> struct C : T, acme::B, acme::OB {
  struct H { C *p; };
  int g() {
    H h{this};
    return h.p->acme::Base::m();
  }
};
int main() { return C<Hides>{}.g(); }
