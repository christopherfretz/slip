// Kiln WP-4668 supplies both tilde rows. The derived-to-base receiver
// conversion still drops the written destroyed type from MemberExpr.
struct Base { ~Base() {} };
struct Derived : Base { ~Derived() {} };
template<class T> void release(Derived *p) { p->Base::~Base(); }
