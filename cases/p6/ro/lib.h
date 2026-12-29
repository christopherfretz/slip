#pragma once
namespace legacy { struct Chk { Chk(const char*, int) {} }; }
#define CHK(b) Chk b(__FILE__, __LINE__)
