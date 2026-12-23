template<class T> struct Inj{ int m=0; friend constexpr int flag(const Inj&); friend constexpr int flag(const Inj&){return 7;} };
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
namespace legacy{  } namespace acme{ inline int hit(const Inj<int>&){return 1;} }
