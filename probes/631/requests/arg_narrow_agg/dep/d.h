inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
template<class T> constexpr int k(){ return sizeof(af<T>()); }
struct B{}; template<class U> int hit(const U&,int){return 0;}
struct G{ char c; };
namespace legacy{ } namespace acme{ int hit(const B&,G); }
