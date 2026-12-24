namespace legacy {
struct B { int m() { return 4; } };
}
struct A { int m() { return 3; } };
template <class T> struct C : T, legacy::B {
  struct H { C *p; };
  int g() {
    H h{this};
    return h.p->T::m();
  }
};
int main() { return C<A>{}.g(); }
