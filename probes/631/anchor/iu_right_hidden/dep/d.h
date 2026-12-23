template<int I> struct Inj{ int v=I; friend constexpr int flag(const Inj&){return 1;} };
template<int I> inline int vt=Inj<I>{}.v;
