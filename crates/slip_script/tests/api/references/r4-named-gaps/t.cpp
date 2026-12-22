struct B {
  int x;
  using type = int;
};
template <class T>
struct U : T {
  using T::x;
  using typename T::type;
};
template <class T>
T designate() {
  return T{.x = 1};
}
template <class T>
struct O {
  void q();
};
template <class T>
struct Friend {
  friend void O<T>::q();
};
U<B> u;
B b = designate<B>();
Friend<int> f;
namespace n {
template <class T>
void tf(T) {}
}
template void n::tf<long>(long);
