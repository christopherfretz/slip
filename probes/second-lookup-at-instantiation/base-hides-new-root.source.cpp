namespace legacy {
struct B { int m() { return 1; } };
struct OB { int m() { return 2; } };
typedef B Base;
}
struct Hides {
  struct acme { typedef ::legacy::OB Base; };
};
template <class T> struct C : T, legacy::B, legacy::OB {
  struct H { C *p; };
  int g() {
    H h{this};
    return h.p->legacy::Base::m();
  }
};
int main() { return C<Hides>{}.g(); }
