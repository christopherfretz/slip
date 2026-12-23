inline int n=0; inline int next(){return ++n;}
template<class T> int& sl(){ static thread_local int v=next(); return v; }
template<class T> auto af(){ return sl<T>(); }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> struct C{ decltype(af<T>()) k; };
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
