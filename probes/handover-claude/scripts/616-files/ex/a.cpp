struct Z { int k = 0; ~Z() { } };
int unused() { struct L { Z z; ~L() = default; }; return sizeof(L*); }
int used() { struct L { Z z; ~L() = default; }; { L l; } return 0; }
int asked() { struct L { Z z; ~L() = default; }; return noexcept(((L*)0)->~L()); }
struct NS { Z z; ~NS() = default; };
int ctor() { struct L { Z z; L() = default; }; return sizeof(L*); }
