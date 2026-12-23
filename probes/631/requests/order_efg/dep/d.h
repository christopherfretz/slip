inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U0,class U1,class U2,class U3> int hit(const U0&,const U1&,const U2&,const U3&){return 0;}
template<class T> struct C{ decltype(af<T>()) k; };
struct Any{ template<class T> Any(const T&); };
template<class...> struct Tu{};
namespace legacy{ } namespace beta{ struct F{}; int hit(const Any&,const Any&,const Any&,C<long>); }
namespace acme{ struct G{}; int hit(const Any&,const Any&,const Any&,C<int>); }
