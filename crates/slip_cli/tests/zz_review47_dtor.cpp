struct VB { virtual ~VB() {} };
struct Inh : VB {};                              // implicit, inherited virtual
struct Inh2 : Inh {};                            // indirect only (direct base Inh has implicit virtual dtor)
struct Def : VB { ~Def() = default; };           // defaulted user-declared
struct DefOut : VB { ~DefOut(); };
DefOut::~DefOut() = default;
struct UD : VB { ~UD() {} };                     // user-declared, not marked virtual
struct Fin final : VB {};                        // final
struct FinD final : VB { ~FinD() override {} };  // override spelled
struct DB { virtual ~DB() = delete; };
struct DelD : DB { ~DelD() = delete; };          // deleted override of deleted
struct ImplDel : DB {};                          // implicit dtor deleted (base dtor deleted)
struct PVB { virtual ~PVB() = 0; };
PVB::~PVB() {}
struct PVD : PVB {};                             // pure virtual base dtor
template <class T> struct TD : T {};             // dependent base
TD<VB> tdvb;                                     // instantiation
template <class T> struct TN : VB { T t; };      // non-dependent base in template
TN<int> tni;
struct Priv { private: virtual ~Priv() {} friend struct PrivD; };
struct PrivD : Priv {};
struct M1 { virtual ~M1() {} }; struct M2 {};
struct Multi : M2, M1 {};
struct VirtBase : virtual VB {};                 // virtual inheritance
struct Union_holder : VB { union { int a; float b; }; };
struct ExplicitSpecBase { virtual ~ExplicitSpecBase(); };
template <class T> struct TS : ExplicitSpecBase {};
template <> struct TS<int> : ExplicitSpecBase { ~TS(); };
extern template struct TS<char>;
int main() { Inh i; Def d; UD u; Fin f; PVD p; Multi m; VirtBase vb; return 0; }
