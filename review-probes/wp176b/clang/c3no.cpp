namespace bn { struct B {}; }
namespace in { struct J; }
namespace bn { int f(void*); }
in::J* jp;
int u = f(jp);
namespace in { struct J : bn::B {}; }
