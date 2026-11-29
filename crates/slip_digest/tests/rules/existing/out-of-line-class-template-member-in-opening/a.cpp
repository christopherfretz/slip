namespace acme { int x() { return 0; } }
namespace legacy {
  template <class T> struct Box {
    int f();
    static int s;
  };
  template <class T> int Box<T>::f() { return 1; }
  template <class T> int Box<T>::s = 2;
}
int use_box() { legacy::Box<int> b; return b.f() + legacy::Box<int>::s; }
