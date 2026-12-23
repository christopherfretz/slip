inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> struct Qm{ Qm(); template<class U,class=decltype(af<T>())> Qm(U&&); };
struct M{ Qm<int> q; };
M& mr();
namespace legacy{ } namespace acme{ template<class T,int=sizeof(T(mr()))> int hit(const B&,T*); }
template<class T> constexpr int cf(){ return sizeof(M(mr())); }
