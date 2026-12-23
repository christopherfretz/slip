inline int n=0; inline int next(){return ++n;}
template<int I> struct N { static inline int m = next(); };
template<int I> inline int* vt = &N<I>::m;
