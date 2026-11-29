namespace acme {
  template <class T> struct Box { int f(); };
  template <class T> int Box<T>::f() { return 1; }
  template <class T> struct Box<T*> { int f(); };
  template <class T> int Box<T*>::f() { return 2; }
  template <> int Box<char>::f() { return 3; }
}
namespace legacy { int y() { return 0; } }
int use_box() {
  acme::Box<int> a; acme::Box<int*> b; acme::Box<char> c;
  return a.f() + b.f() + c.f() + legacy::y();
}
