. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/589; cd $BUILD/wt/589
bash $BUILD/heavy.sh cargo build -p slip_cli 2>&1 | grep -E "^error|Finished|^  *-->" ; cp $BUILD/target/589/debug/slip $BUILD/589-probe/slip-z4
cd $BUILD/589-probe
(ZZ_MUT=own python3 -u q.py ./slip-z4 own > own.txt 2>&1 & ZZ_MUT=own_keep python3 -u q.py ./slip-z4 ownk via_alias via_alias_macro via_block via_o_moved via_struct via_tmpl two_same_step via_macro > ownk.txt 2>&1; python3 -u q.py $BUILD/target/f3-main/debug/slip mainx two_root two_root_sub fob sub_func hdr_foreign_sub via_alias via_alias_macro via_block via_o_moved via_struct via_tmpl two_same_step > mainx.txt 2>&1; wait)
echo done
