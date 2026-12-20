template <class T> struct Ptr { T *p; T *operator->() const { return p; } };
struct Base { template <class E> bool isA() const { return false; } };
template <class T> struct Expected {
  Ptr<Base> *storage;
  template <class E> bool errorIsA() const { return (*storage)->template isA<E>(); }
};
struct Pause {};
int helper() { return 0; }
int use(Expected<int> e) { return helper() + e.errorIsA<Pause>(); }
