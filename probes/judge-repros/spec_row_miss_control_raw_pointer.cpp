struct State {
  template <class T> int get() const { return 0; }
};
template <class T> int has(State *s) { return s->get<T>(); }
int helper() { return 0; }
int use(State *s) { return helper() + has<int>(s); }
