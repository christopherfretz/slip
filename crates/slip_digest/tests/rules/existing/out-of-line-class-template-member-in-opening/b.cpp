namespace acme { int x() { return 0; } }
namespace acme {
  template <class T> struct Box {
    int f();
    static int s;
  };
  template <class T> int Box<T>::f() { return 1; }
  template <class T> int Box<T>::s = 2;
}
int use_box() { acme::Box<int> b; return b.f() + acme::Box<int>::s; }
