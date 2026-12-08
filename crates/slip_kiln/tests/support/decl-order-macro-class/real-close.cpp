namespace legacy::detail {}

#define M(decl) \
  namespace legacy::detail::inner { decl } \
  struct C { void run() { using namespace legacy::detail; }

M(int f();)
};
