inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class U> int* begin(const U&){return 0;} template<class U> int* end(const U&){return 0;}
struct R0{};
template<class T> struct C{ decltype(af<T>()) k; };
namespace legacy{ } namespace acme{ int* begin(C<int>); }
