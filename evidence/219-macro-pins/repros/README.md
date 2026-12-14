# Macro pin reductions

All three inputs pass `clang++-19 -std=c++20 -fsyntax-only`. The migration
controls use Slip `97e6585c7` and Kiln `6c57c29bc`, with one closed-world
compile command, the fixture directory owned, and `legacy -> updated`.
The retained CLI and shape replay produce the following.

| Input | Slip and Kiln result |
| --- | --- |
| `one-invocation-root.cpp` | `rename_projection` pins the specialization under the macro-written namespaces. The body spelling of its primary name also pins the primary via a Map refusal. The function-like macro is owned, with no paste, stringize or conditional. Removing either pin alone frees zero. Removing both frees two in the final fold. |
| `mixed-member-invocation.cpp` | W2 records `mixed_member_invocation` for the invocation containing a declared-only function and a moving class. The function-like expansion supplies two declarators; their names come from arguments and their declaration heads from the replacement list. The mover also has `stay_not_honoured` in its adopted round. Removing its pin frees one in the final fold. |
| `argument-and-body.cpp` | A tier-1 edit changes the written argument `legacy::mover()` to `updated::mover()`. The macro body still calls the retained function. There are no macro pins. |

The first two fixtures exercise the distinct producer facts behind the
two fold causes. The third is a positive control for the existing argument
edit tier.
