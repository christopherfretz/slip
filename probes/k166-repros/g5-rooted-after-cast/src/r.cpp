#include "r.h"
using namespace legacy;
using namespace legacy::support;
using namespace msgpack;
int Reader::read() { return endian::other() + (int)endian::read<char, Endianness>(Current); }
