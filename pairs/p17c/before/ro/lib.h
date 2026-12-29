#pragma once
namespace legacy { namespace cfg {                      // read-only classes in the project namespace
struct Base { static int reg(Base*) { return 0; } };
struct CfgA : Base { explicit CfgA(const char*) {} };
} }
