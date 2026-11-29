namespace ns {
struct A { friend void a_hf(A) {} };
void b_before(int);
struct B { friend void b_before(int); friend void b_after(int); };
void b_after(int);
template <class T> struct C { template <class U> friend void c_tf(C, U) {} };
C<int> ci;
struct C2 { template <class U> friend void c2_tf(C2, U) {} };
struct D { struct In { friend void d_hf(In) {} }; };
void e_outer() { void e_blk(int); struct L { friend void e_blk(int); }; }
void f_exist();
struct F { friend class FX; friend void f_exist(); };
template <class T> struct G { friend class GX; friend struct GY; friend void g_decl(int); };
G<int> gi;
inline namespace v1 { struct H { friend void h_inl(H) {} }; }
namespace { struct I { friend void i_unn(I) {} }; }
template <class Derived, class T> struct iterator_facade_base {
  friend Derived operator+(int, const Derived &d) { return d; }
};
template <class K> struct DenseMapIterator : iterator_facade_base<DenseMapIterator<K>, K> {
  friend bool operator==(const DenseMapIterator &, const DenseMapIterator &) { return true; }
  friend bool operator!=(const DenseMapIterator &, const DenseMapIterator &) { return false; }
};
inline void use_it() { DenseMapIterator<int> a, b; (void)(a == b); (void)(a != b); (void)(1 + a); c_tf(ci, 1); }
template <class T> struct J { friend void j_hf(J) {} };
template struct J<long>;
extern template struct J<short>;
}
