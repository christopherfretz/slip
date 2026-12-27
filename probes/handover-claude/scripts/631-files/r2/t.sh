# t.sh <log> <cargo test args...>
log=$1; shift; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/472f; cd $BUILD/wt/472f
nice -n 5 bash $BUILD/heavy.sh cargo test -p slip_cli "$@" > $log 2>&1; echo rc $? $(date +%T) >> $log
