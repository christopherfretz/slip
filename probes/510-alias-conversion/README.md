# An alias hides the diagnostic that justified a pin

Run `python3 probes/510-alias-conversion/run.py /path/to/slip` with a
C++20 compiler on PATH. The two readers share a budget of two judgments.

At 6f989dcea the conversion at `FUN(0)` already has a Changed finding
before any import. The same-step import of `::acme::f` into legacy
removes the diagnostic that would justify a terminal pin. The conversion
remains Changed at byte 131 with no target, so the own-site comparison
does not attribute it to the alias. The terminal reset publishes no movers.

With the same-step offer disabled the old spelling is judged first,
the terminal pin is recorded and the published patch has two movers
and 258 bytes. The probe prints the findings and trials from both
judgments so that the owner and the timing can be checked independently.
