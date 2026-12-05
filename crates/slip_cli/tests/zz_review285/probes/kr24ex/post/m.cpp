namespace acme {
template<class T> struct X {
  __attribute__((argument_with_type_tag(mpi,1,2))) int a(void*, int);
};
}
int u() { return acme::X<int>().a(nullptr, 0); }
