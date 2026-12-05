namespace n { struct S {}; }
typedef float v4 __attribute__((vector_size(16)));
template <class T, class U = void> struct PC { static constexpr int v = 0; };
template <class T> struct PC<const T, n::S> { static constexpr int v = 1; };
static_assert(PC<const v4, n::S>::v == 1, "selected");
