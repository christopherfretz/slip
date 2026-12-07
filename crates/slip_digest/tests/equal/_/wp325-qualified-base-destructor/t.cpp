// Kiln WP-4668 supplies both tilde rows. WP-4715 preserves the written
// destroyed type when rebuilding the member on a derived-to-base cast.
struct Base { ~Base() {} };
struct Derived : Base { ~Derived() {} };
template<class T> void release(Derived *p) { p->Base::~Base(); }
