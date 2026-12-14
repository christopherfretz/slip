namespace legacy {
struct Vfs { unsigned __f_type; unsigned f_type; };
bool is_local(Vfs vfs) {
#ifdef __GNU__
  switch (vfs.__f_type) {
#else
  switch (vfs.f_type) {
#endif
  case 1:
    return false;
  default:
    return true;
  }
}

int stay();
}
