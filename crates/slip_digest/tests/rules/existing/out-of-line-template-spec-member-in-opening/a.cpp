namespace acme { int x() { return 0; } }
namespace legacy {
  template <class T> struct Box { int f(); };
  template <class T> int Box<T>::f() { return 1; }
  template <class T> struct Box<T*> { int f(); };
  template <class T> int Box<T*>::f() { return 2; }
  template <> int Box<char>::f() { return 3; }
}
int use_box() {
  legacy::Box<int> a; legacy::Box<int*> b; legacy::Box<char> c;
  return a.f() + b.f() + c.f();
}
