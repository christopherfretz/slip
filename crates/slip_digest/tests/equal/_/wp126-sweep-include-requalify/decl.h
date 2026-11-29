template<class T> struct Box {};
namespace N {
template<class U = int, template<class = long> class TT = Box>
  requires (sizeof(U) > 0)
class X;
struct Helper { int f(int); };
template<class T> struct O {
  template<class U> struct In;
  template<class V> struct S;
};
}
