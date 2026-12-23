inline int n=0; inline int next(){return ++n;}
template<bool B,class T=int> struct eif{}; template<class T> struct eif<true,T>{ using type=T; };
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> struct I{ using type=int; };
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
template<class T> constexpr int ff(bool b){ if(b) return *&X<T>::m; return 1; }
namespace legacy{ } namespace acme{ template<class T> typename eif<(ff<typename I<T>::type>(false)==2),int>::type hit(T){return 1;} }
