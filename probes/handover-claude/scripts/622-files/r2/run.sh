#!/bin/bash
# run.sh <absolute log> <cargo args...>
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/622; cd $BUILD/wt/622
log=$1; shift
bash $BUILD/heavy.sh cargo "$@" > "$log" 2>&1; echo "END $?" >> "$log"
