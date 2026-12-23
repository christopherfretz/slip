struct Tag{ friend constexpr int flag(Tag); };
template<int I> struct Inj{ int v=I; friend constexpr int flag(Tag){return 1;} };
template<int> struct K{};
template<class X,class=K<1>> struct Def{ static constexpr int v=0; };
template<class X> struct Def<X,K<flag(X{})>>{ static constexpr int v=1; };
template<int I> struct Out{ struct In{ int v=I; friend constexpr int flag(Tag){return 1;} }; };
template<int I> inline const int vt=typename Out<I>::In{}.v;
