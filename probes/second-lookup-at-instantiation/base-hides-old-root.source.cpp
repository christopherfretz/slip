namespace legacy {
struct B { int m() { return 4; } };
struct OB { int m() { return 50; } };
}
struct Hides : legacy::OB {
  struct legacy { typedef ::legacy::OB B; };
};
template <class T> struct C : T, ::legacy::B {
  struct H { C *p; };
  int g() {
    H h{this};
    return h.p->legacy::B::m();
  }
};
int main() { return C<Hides>{}.g(); }
