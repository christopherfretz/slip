#pragma once
#ifdef VEND_USER_CONFIG
#  include VEND_USER_CONFIG
#endif
namespace vend { template <class T> struct Box { T t; }; }
