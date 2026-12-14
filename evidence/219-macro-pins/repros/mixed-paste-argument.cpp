#define MATCHER(Name) \
  void Name ## Helper(); \
  const char *Name() { return #Name; }

namespace legacy {
MATCHER(Mover)
}

void use() { legacy::MoverHelper(); }
