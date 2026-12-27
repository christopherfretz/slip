# . env.sh <20|23>: the environment of one standard's tree and corpus
. $ENV_FILE; S=$1; R=$BUILD/619c/cxx$S
export SLIP_CORPUS_DIR=$R/corpus CARGO_MANIFEST_DIR=$R/slip/xtask CARGO_TARGET_DIR=$R/target
XT=$BUILD/target/main/release/xtask SLIP=$BUILD/target/main/release/slip
cd $R/slip
