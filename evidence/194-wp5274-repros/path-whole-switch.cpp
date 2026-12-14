namespace legacy {
struct Vfs { unsigned __f_type; unsigned f_type; };
bool is_local(Vfs vfs) {
#ifdef __GNU__
  unsigned type = vfs.__f_type;
#else
  unsigned type = vfs.f_type;
#endif
  switch (type) {
  case 1:
    return false;
  default:
    return true;
  }
}

int stay();
}
