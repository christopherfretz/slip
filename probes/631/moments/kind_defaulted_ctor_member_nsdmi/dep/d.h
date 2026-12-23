inline int n=0; inline int next(){return ++n;}
template<bool B,class T=int> struct eif{}; template<class T> struct eif<true,T>{ using type=T; };
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> struct Y{ static int m; }; template<class T> int Y<T>::m=next();
template<class T> struct I{ using type=int; };
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
template<class T> int g(){ return X<T>::m; }
template<class T> constexpr const int* cf(){ return &X<T>::m; }
template<class T> const int* pf(){ return &X<T>::m; }
template<class T> auto af(){ return X<T>::m; }
template<class T> inline const int* vt=&X<T>::m;
template<class T> inline const int* vc=cf<T>();
template<class T> inline const int* vp=pf<T>();
template<class T> inline const int* (*vl)()=+[]()->const int*{ return &X<T>::m; };
template<class T> inline const int* (*vfp)()=&pf<T>;
template<class T> int gv(){ return *vt<T>; }
template<class T> int gc(){ return *cf<T>(); }
template<class T> struct M{ static int s(){ return X<T>::m; } int v=X<T>::m; };
template<class T> struct D{ int k; D():k(X<T>::m){} };
template<class T> int g2(){ return g<T>(); }
template<class T> int h(){ return Y<T>::m; }
template<class T> int h2(){ return h<T>(); }
template<class T> struct Z{ static const int m; }; template<class T> const int Z<T>::m=next();
template<class T> struct CV{ operator int() const { return X<T>::m; } };
struct CT{ template<class T> operator T() const { return X<T>::m; } };
template<class T> struct IC{ virtual ~IC()=default; int v=X<T>::m; };
template<class T> struct W{ W(){ n+=0*X<T>::m; } }; template<class T> struct ICM{ W<T> w; };
template<class T> struct WN{ int k=X<T>::m; WN()=default; }; template<class T> struct ICN{ WN<T> w; int z=0; ICN()=default; };
template<class T> struct WD{ ~WD(){ n+=0*X<T>::m; } }; template<class T> struct IDM{ WD<T> w; };
template<class T> int da(int v=X<T>::m){ return v; }
template<class T> struct DM{ static int s(int v=X<T>::m){ return v; } };
template<class T> int ne() noexcept(&X<T>::m!=nullptr){ return 0; }
namespace legacy{ } namespace acme{ template<class T> typename eif<(sizeof(T)>99),int>::type hit(T){return 1;} }
