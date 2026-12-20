template <class T> struct Ptr { T *p; T *operator->() const { return p; } };
struct Control { template <class Sig, class... A> int call(A... a) { return sizeof...(A); } };
struct Session {
  Ptr<Control> epc;
  template <class Sig, class... A> int call(A... a) { return epc->call<Sig, A...>(a...); }
};
int helper() { return 0; }
int use(Session &s) { return helper() + s.call<void(int)>(1, 2); }
