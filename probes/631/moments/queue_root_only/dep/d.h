inline int n=0; inline int next(){return ++n;}
template<bool B,class T=int> struct eif{}; template<class T> struct eif<true,T>{ using type=T; };
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> struct Y{ static int m; }; template<class T> int Y<T>::m=next();
template<class T> struct I{ using type=int; };
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
template<class T> struct VI { static int m; }; template<class T> int VI<T>::m=next();
template<class T> int gI(){ return VI<T>::m; }
template<class T> int ggI(){ return gI<T>(); }
template<class T> int gggI(){ return ggI<T>(); }
template<class T> constexpr int* cfI(){ return &VI<T>::m; }
template<class T> int* pfI(){ return &VI<T>::m; }
template<class T> inline int* vtI=&VI<T>::m;
template<class T> inline int* vpI=pfI<T>();
template<class T> inline int* (*vfpI)()=&pfI<T>;
template<class T> int gvI(){ return *vtI<T>; }
template<class T> int gcI(){ return *cfI<T>(); }
template<class T> int gpI(){ return *vpI<T>; }
template<class T> int glI(){ return []{ return VI<T>::m; }(); }
template<class T> struct MI{ static int s(){ return VI<T>::m; } };
template<class T> struct DI{ int k; DI():k(VI<T>::m){} };
template<class T> struct WI{ virtual int f(){ return VI<T>::m; } };
template<class T> struct CI{ operator int() const { return VI<T>::m; } };
template<class T> struct VL { static int m; }; template<class T> int VL<T>::m=next();
template<class T> int gL(){ return VL<T>::m; }
template<class T> int ggL(){ return gL<T>(); }
template<class T> int gggL(){ return ggL<T>(); }
template<class T> constexpr int* cfL(){ return &VL<T>::m; }
template<class T> int* pfL(){ return &VL<T>::m; }
template<class T> inline int* vtL=&VL<T>::m;
template<class T> inline int* vpL=pfL<T>();
template<class T> inline int* (*vfpL)()=&pfL<T>;
template<class T> int gvL(){ return *vtL<T>; }
template<class T> int gcL(){ return *cfL<T>(); }
template<class T> int gpL(){ return *vpL<T>; }
template<class T> int glL(){ return []{ return VL<T>::m; }(); }
template<class T> struct ML{ static int s(){ return VL<T>::m; } };
template<class T> struct DL{ int k; DL():k(VL<T>::m){} };
template<class T> struct WL{ virtual int f(){ return VL<T>::m; } };
template<class T> struct CL{ operator int() const { return VL<T>::m; } };
namespace legacy{ } namespace acme{ template<class T> typename eif<(&pfI<typename I<T>::type> ==nullptr),int>::type hit(T){return 1;} }
