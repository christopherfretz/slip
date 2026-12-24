template <int N> struct Id {};
template <class T> struct B {};

int f(B<Id<21>> *p) {
  delete p;
  return 1;
}

int f2(int a, B<Id<21>> *p) {
  delete p;
  return a;
}

int main() {
  int a = 3;
  return f(new B<Id<21>>) + f2(a, new B<Id<21>>);
}
