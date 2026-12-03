struct __attribute__((abi_tag("T1"))) X {};
namespace legacy { inline namespace v1 __attribute__((abi_tag("T1"))) { X dep(); } }
