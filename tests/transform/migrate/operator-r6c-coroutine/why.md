09 §4 S4, §5.1 M4, §6.2 R6c, R4: coroutine customisation points (`promise_type`
members move with `Task`; non-member `operator co_await(DepAwaitable)` stays in
`legacy` by S4) are kept by R6c when `Task` and `run` move to `acme`.
Pre-image: minimal `std::coroutine_*` and read-only `legacy::DepAwaitable`;
owned `legacy::operator co_await`, `legacy::Task`, `legacy::run`, and global
coroutine `stays(legacy::DepAwaitable)` awaiting `d` by ADL alone.
Post-image: `operator co_await` stays in `legacy` (S4+M4); `Task` and `run` move
to `acme` with `legacy::DepAwaitable` (R4) and `co_await d` kept (R6c); `stays`
respells `acme::Task` (R3).
Wrong edit: moving `operator co_await` into `acme` fails to compile `co_await d` in `stays`.
