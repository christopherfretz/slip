#pragma once
namespace legacy { namespace vend { enum Status { OK = 0 }; } }   // read-only
int report(const char* text, bool ok);
#define EXPECT_OK(x) report(#x, (x) == 0)                         // a test macro that prints its argument
