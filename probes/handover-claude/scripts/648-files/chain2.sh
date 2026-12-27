#!/bin/bash
# migrate_run and relocate_render_verify: base (shim off), g++-14 only, g++-14 at -O0 and -O2
. $ENV_FILE
cd $BUILD/648-scratch
while pgrep -f '677-scratch/suites.s[h]' >/dev/null; do sleep 5; done
mv shim/on shim/off
python3 runbins.py base2 - 0 slip_cli/migrate_run
mv shim/off shim/on
python3 runbins.py c14 14 0 slip_cli/migrate_run slip_cli/relocate_render_verify
python3 runbins.py o2m 13,14,13O2,14O2 1 slip_cli/migrate_run
echo CHAIN2-DONE
