// visibility is the opening's own: it applies to the declarations of that block only.
namespace n __attribute__((visibility("hidden"))) { void f() {} struct S { virtual void v(); }; void S::v() {} void und_h(); }
namespace n { void g() {} struct T { virtual void v(); }; void T::v() {} void und_d(); }
namespace n __attribute__((type_visibility("hidden"))) { void h() {} struct U { virtual void v(); }; void U::v() {} }
void use() { n::und_h(); n::und_d(); }
