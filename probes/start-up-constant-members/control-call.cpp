// The control: the same member as in `static-member-literal.cpp`, initialized
// by a call. Each compiler runs it at start-up.
bool f();
template <class T> struct TypeIdHelper {
  static bool dummy_;
};
template <class T> bool TypeIdHelper<T>::dummy_ = f();

const void *id() { return &TypeIdHelper<int>::dummy_; }
