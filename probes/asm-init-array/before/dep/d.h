// read-only for the move
inline int n = 0;
extern "C" inline __attribute__((used)) void f1() { n = n * 4 + 1; }
extern "C" inline __attribute__((used)) void f3() { n = n * 4 + 3; }
template <class T> __attribute__((used)) void reg() {
  asm(".pushsection .init_array,\"aw\"; .quad %c0; .popsection" :: "i"(sizeof(T) == 4 ? &f1 : &f3));
}
template <class T> auto af() { return &reg<T>; }
template <class T> struct C { decltype(af<T>()) k; };
struct B {};
template <class U, class V> int hit(const U&, const V&) { return 0; }
namespace legacy {}
namespace acme { int hit(const B&, C<int>); }
