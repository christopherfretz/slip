namespace legacy { struct B { int m() { return 4; } }; }
struct OB { int m() { return 50; } };
struct Other : legacy::B, OB { struct legacy { typedef OB B; }; };
template <class T> struct C {
  struct M : legacy::B {};
  struct K { M *p; };
  struct E : T, virtual K {};
  int g(E &e) { return e.p->legacy::B::m(); }
};
struct X : virtual C<X>::K { Other *p; };
int main() { static C<X>::E e; Other o; e.X::p = &o; C<X> c; return c.g(e); }
