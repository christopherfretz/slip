struct B {
  template <class T> static constexpr bool S() { return true; }
  template <class T> void operator()(T&& t) const noexcept(S<T&>()) { (void)S<T>(); }
};
int main() { B{}(1); }
