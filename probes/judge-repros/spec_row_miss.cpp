struct State {
  template <class T> int get() const { return 0; }
};
struct Ref { State *p; State *operator->() const { return p; } };
template <class T> int has(Ref s) { return s->get<T>(); }
int helper() { return 0; }
int use(Ref s) { return helper() + has<int>(s); }
