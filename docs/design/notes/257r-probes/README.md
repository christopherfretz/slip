Probes of design 257r. `oracle-probes.sh` writes only under `./work`; `oracle-probes.out` is its output.
The directory `work/link` held a symbolic link to the system compiler and the link is removed: never write to a path that links to the host compiler (see the design's section 0).
