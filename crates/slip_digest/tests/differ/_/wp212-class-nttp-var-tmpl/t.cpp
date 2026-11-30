#include "side.h"
// WP-212: class-type NTTP holding a pointer to a variable template specialisation.
template <class T> int v = 0;
struct Box { int* p; };
template <Box b> int ei() { return 0; }
#ifdef B
template int ei<Box{&v<long>}>();
#else
template int ei<Box{&v<int>}>();
#endif
