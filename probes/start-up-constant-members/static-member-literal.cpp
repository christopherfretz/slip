// A static data member of a class template, not const and not constinit, that
// is defined out of its class with a literal. googletest's `TypeIdHelper<T>`
// has this form.
template <class T> struct TypeIdHelper {
  static bool dummy_;
};
template <class T> bool TypeIdHelper<T>::dummy_ = false;

const void *id() { return &TypeIdHelper<int>::dummy_; }
