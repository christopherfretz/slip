inline int n=0; inline int next(){return ++n;}
template<bool B,class T=int> struct eif{}; template<class T> struct eif<true,T>{ using type=T; };
template<class T> struct X{ static int m; }; template<class T> int X<T>::m=next();
template<class T> struct I{ using type=int; };
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
namespace legacy{ } namespace acme{ template<class T> typename eif<(&X<typename I<T>::type>::m==nullptr),int>::type hit(T){return 1;} }
