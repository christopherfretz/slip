namespace legacy { extern "C" int w(); }
inline int dep_use() { return legacy::w(); }
