inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> constexpr int k(){ return sizeof(af<T>()); }
template<class T> constexpr int kk(){ if constexpr(sizeof(T)!=0) return 1; else return k<T>(); }
namespace legacy{ } namespace acme{ template<class T,int=kk<T>()> int hit(const B&,T); }
