struct Ok { };
struct Ar { int operator[](Ok) const; };
struct Q {
  template<class T> static auto f(T, Ar t) -> decltype(t[([] { return T{}; }())]) { return 7; }
};
int main() { return Q::f(Ok{}, Ar{}); }
