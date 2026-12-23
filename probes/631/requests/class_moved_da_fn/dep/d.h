inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; C(){} };
template<bool B,class T=int> struct eif{}; template<class T> struct eif<true,T>{ using type=T; };
template<class T> struct I{ using type=int; };
template<class T> char(&sz(T,int=sizeof(C<typename I<T>::type>)))[1];
template<class T> constexpr int cf(){ return sizeof(C<T>); }
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
namespace legacy{ } namespace acme{ template<class T> typename eif<(sizeof(sz(T()))==0),int>::type hit(T); }
