inline int n=0; inline int next(){return ++n;}
template<int I> struct N{ static inline int m=next(); };
template<int I> int g(){ return N<I>::m; }
