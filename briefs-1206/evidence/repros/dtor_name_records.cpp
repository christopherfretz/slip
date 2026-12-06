// I-DTOR check: what Kiln records for destructor names called by member
// access inside a class template (shapes of llvm/Support/Error.h Expected<T>
// and ErrorOr<T>: `this->~Expected()`, `getStorage()->~storage_type()`), plus
// a destroyed type holding a template argument and one holding an expression.
template <int N> struct W { };
template <class T> struct Expected {
  using storage_type = T;
  alignas(T) char buf[sizeof(T)];
  storage_type *getStorage() { return reinterpret_cast<storage_type *>(buf); }
  ~Expected() { getStorage()->~storage_type(); }
  void reset() { this->~Expected(); }
  void reset2() { this->~Expected<T>(); }
  void w(W<sizeof(T)> *p) { p->~W<sizeof(T)>(); }
};
struct X { ~X() {} };
void use() { Expected<X> e; e.reset(); e.reset2(); e.w(nullptr); }
