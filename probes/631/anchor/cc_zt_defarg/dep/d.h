inline int n=0; inline int next(){return ++n;}
template<int I> struct N { static inline int m = next(); };
template<int I> inline int* vt = &N<I>::m;
template<int I> int* fp(){ return &N<I>::m; }
template<int I> constexpr int* cfp(){ return &N<I>::m; }
template<int I> inline int* wt = cfp<I>();
template<int I> inline int (*zt)() = +[]{ return N<I>::m; };
template<int I> inline int* const ct = &N<I>::m;
