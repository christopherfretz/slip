template<class T> struct Inj{ int m=0; int f() const{return 7;} friend constexpr int flag(const Inj&); };
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
namespace legacy{  } namespace acme{ inline int hit(const Inj<int>&){return 1;} }
