#pragma once
// Like a mocking library's method macro: a class-scope static_assert whose message stringizes the argument list.
#define PP_STR(...) PP_STR_I(__VA_ARGS__)
#define PP_STR_I(...) #__VA_ARGS__
#define METHOD(R, name, args) \
    static_assert(true, PP_STR(args) " should be enclosed in parentheses."); \
    R name args const { return R(); }
namespace legacy::vend { struct Handle {}; }
