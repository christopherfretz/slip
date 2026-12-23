inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
struct VB{ virtual int f()=0; };
template<class T> struct Vt:VB{ virtual int f(){ return X<T>::m; } constexpr Vt(){} constexpr int g() const{ return 1; } };
template<class T> int fb(){ Vt<T> v; return 0; }
namespace legacy{ } namespace acme{ template<class T,int=(&fb<T>!=nullptr)> int hit(const B&,T); }
