inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> struct H{ struct I{ enum class K:int; }; };
template<class T> enum class H<T>::I::K:int{ v=sizeof(af<T>()) };
namespace legacy{ } namespace acme{ template<class T,T=T::v> int hit(const B&,T); }
template<class T> constexpr int cf(){ return (int)H<T>::I::K::v; }
