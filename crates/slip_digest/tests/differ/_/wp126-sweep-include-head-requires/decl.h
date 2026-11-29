template<class T> concept C1 = sizeof(T) == 4;
template<class T> concept C2 = sizeof(T) == 8;
namespace N {
struct A {
  template<class U> void f(U) requires C1<U>;
  template<class U> void f(U) requires C2<U>;
};
}
