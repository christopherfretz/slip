# `lib/Target/X86/X86RegisterInfo.cpp` with `kiln++`

Tool: `kiln++` of the landed front end 4e74e6cc8194, a release build. Command: the unmoved tree's own, `-std=gnu++23`, libstdc++ 13, one process a level. Both ran at the same time, beside other work on the machine, so the wall times are upper bounds.

| Level | Stack overflow | Wall | CPU, s | Peak memory, MiB |
|---|---|---|---|---|
| `-O3` | **y** | 14 min 43 s | 868 | 1,236 |
| `-O0` | **y** | 14 min 29 s | 855 | 1,239 |

The last words are the same at both: `thread 'kiln' has overflowed its stack`, `fatal runtime error: stack overflow, aborting`, signal 6.

## The evaluator's repeating frames

From a sampling profiler on the `-O3` process (two samples a second, 1828 samples, the top 32 KiB of the stack each). The sampling was stopped less than half a minute before that process overflowed. So this is the stack shortly BEFORE the overflow, not at it, and its full depth is not known. The newest frame is first; names are without their hash.

```
kiln_oven::vm::<impl kiln_oven::Oven>::ptr_add_slow
kiln_oven::vm::<impl kiln_oven::Oven>::ptr_add
kiln_oven::vm::<impl kiln_oven::Oven>::ptr_add_op
kiln_oven::vm::<impl kiln_oven::Oven>::ptr_add_or_unsized
kiln_oven::vm::<impl kiln_oven::Oven>::run_loop
kiln_oven::vm::<impl kiln_oven::Oven>::exec
kiln_oven::value::<impl kiln_oven::Oven>::eval_at
kiln_oven::value::<impl kiln_oven::Oven>::eval_var_init
kiln_oven::value::<impl kiln_oven::Oven>::resolve_var_in
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
kiln_oven::value::<impl kiln_oven::Oven>::thaw_ptr
kiln_oven::value::<impl kiln_oven::Oven>::thaw_into
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
kiln_oven::vm::<impl kiln_oven::Oven>::run_loop
kiln_oven::vm::<impl kiln_oven::Oven>::exec
kiln_oven::value::<impl kiln_oven::Oven>::eval_at
kiln_oven::value::<impl kiln_oven::Oven>::eval_var_init
kiln_oven::value::<impl kiln_oven::Oven>::resolve_var_in
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
kiln_oven::value::<impl kiln_oven::Oven>::thaw_ptr
kiln_oven::value::<impl kiln_oven::Oven>::thaw_into
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
kiln_oven::vm::<impl kiln_oven::Oven>::run_loop
kiln_oven::vm::<impl kiln_oven::Oven>::exec
kiln_oven::value::<impl kiln_oven::Oven>::eval_at
kiln_oven::value::<impl kiln_oven::Oven>::eval_var_init
kiln_oven::value::<impl kiln_oven::Oven>::resolve_var_in
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
kiln_oven::value::<impl kiln_oven::Oven>::thaw_ptr
kiln_oven::value::<impl kiln_oven::Oven>::thaw_into
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
kiln_oven::vm::<impl kiln_oven::Oven>::run_loop
kiln_oven::vm::<impl kiln_oven::Oven>::exec
kiln_oven::value::<impl kiln_oven::Oven>::eval_at
kiln_oven::value::<impl kiln_oven::Oven>::eval_var_init
kiln_oven::value::<impl kiln_oven::Oven>::resolve_var_in
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
kiln_oven::value::<impl kiln_oven::Oven>::thaw_ptr
kiln_oven::value::<impl kiln_oven::Oven>::thaw_into
kiln_oven::value::<impl kiln_oven::Oven>::resolve_global
```

*Reading, from the frames:* the initialiser of one global is run (`eval_var_init`, `exec`, `run_loop`); it names another global, which is resolved (`resolve_global`, `resolve_var_in`) by running its initialiser in turn, and a finished value is thawed by resolving every global it points to (`thaw_into`, `thaw_ptr`, `resolve_global`). In the file, every `TargetRegisterClass` points to a list of its super-classes, and every list points to classes again.

*Not shown:* why it takes a quarter of an hour. Two small programs with that pattern alone (8 to 20 classes, each with a list of all classes before it; once plain, once with a member that has a `constexpr` constructor) compile in 0.02 s. So the pattern is not enough, and no small program for it exists yet.
