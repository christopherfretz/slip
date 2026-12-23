// A static data member of a member template of a class template, not const and
// not constinit, that is defined out of its class with addresses of functions.
// LLVM's `UniqueFunctionBase<...>::CallbacksHolder<...>::Callbacks` has this
// form.
template <class R> struct Base {
  struct alignas(8) Table {
    R (*call)(void *);
    void (*move)(void *, void *);
    void (*destroy)(void *);
  };
  template <class C> static R callImpl(void *c) { return (*static_cast<C *>(c))(); }
  template <class C> static void moveImpl(void *to, void *from) {
    *static_cast<C *>(to) = *static_cast<C *>(from);
  }
  template <class C> static void destroyImpl(void *c) { static_cast<C *>(c)->~C(); }
  template <class C> struct Holder {
    static Table callbacks;
  };
};
template <class R>
template <class C>
typename Base<R>::Table Base<R>::Holder<C>::callbacks = {
    &callImpl<C>, &moveImpl<C>, &destroyImpl<C>};

struct Three {
  int operator()() { return 3; }
};
const void *table() { return &Base<int>::Holder<Three>::callbacks; }
