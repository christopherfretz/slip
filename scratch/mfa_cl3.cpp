template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class U> requires C<U> class X;
template<class V> struct S {
  template<class U> requires D<U> friend class X;
};
S<int> s;
template<class U> requires C<U> class X {};
X<int> x;
}
