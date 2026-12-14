namespace legacy {
namespace yaml {
template <class T> struct Trait {};
}
}

#define SPECIALIZE(T) \
  namespace legacy { namespace yaml { \
  template <> struct Trait<T> { static constexpr bool flow = true; }; \
  } }

SPECIALIZE(int)
