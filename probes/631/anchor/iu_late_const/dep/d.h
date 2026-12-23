struct Tag{ friend constexpr int flag(Tag); };
template<int I> struct Inj{ int v=I; friend constexpr int flag(Tag){return 1;} };
template<int I> inline const int vt=Inj<I>{}.v;
