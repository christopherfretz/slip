#include "r.h"
int main() { char c = 0; legacy::msgpack::Reader r{&c}; return r.read(); }
