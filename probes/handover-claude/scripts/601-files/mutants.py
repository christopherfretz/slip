L=(['-p','slip_exec','--lib'],['exit_tests'],'crates/slip_exec')
TS=(['-p','xtask','--test','transform_stop'],[],'xtask')
DROP='''                    let written = listed.map_or(Ok(()), |i| {
                        st.held.swap_remove(i);
                        at(At::Drop, sh);
                        sh.give_back(&mut st, b)
                    });
                    drop(st);
'''
REL='''        at(At::ReleaseWrite, self);
        let written: Vec<_> = bytes.iter().map(|&b| self.give_back(&mut st, b)).collect();
        let pending: Vec<Deliver> = st.pending.drain(..).map(|(_, d)| d).collect();
        drop(st);
'''
M={
'none':([],L),
'drop: remove, unlock, write':([(J,DROP,'''                    st.held.swap_remove(listed.unwrap());
                    drop(st);
                    at(At::Drop, sh);
                    let written = (&sh.fifo).write_all(&[b]);
''')],L),
'drop: write, then lock and remove':([(J,DROP,'''                    let _ = listed;
                    drop(st);
                    let written = (&sh.fifo).write_all(&[b]);
                    at(At::Drop, sh);
                    let mut st = sh.lock();
                    if let Some(i) = st.held.iter().position(|&h| h == b) { st.held.swap_remove(i); }
                    drop(st);
''')],L),
'release: take, unlock, write':([(J,REL,'''        let pending: Vec<Deliver> = st.pending.drain(..).map(|(_, d)| d).collect();
        drop(st);
        at(At::ReleaseWrite, self);
        let written: Vec<_> = bytes.iter().map(|&b| (&self.fifo).write_all(&[b])).collect();
''')],L),
'release: released not set':([(J,'''        st.released = true;
        let bytes = std::mem::take(&mut st.held);''','''        let bytes = st.held.clone();''')],L),
'release: skips the newest byte':([(J,'''        let bytes = std::mem::take(&mut st.held);''','''        let mut bytes = std::mem::take(&mut st.held);
        bytes.pop();''')],L),
'drop: writes though released':([(J,'''                if st.released {
                    // `release_all` already wrote this byte back.
                    return;
                }''','''                if st.released {
                    let _ = sh.give_back(&mut st, b);
                    return;
                }''')],L),
'finish: no release_all':([(S,'''    crate::jobserver::release_all();
    code
''','''    code
''')],L),
'guard: does nothing':([(J,'''    fn drop(&mut self) {
        release_all();
    }''','''    fn drop(&mut self) {}''')],L),
'transform: no signal path':([(T,'''    crate::test_runner::install_signal_handlers();
''','')],TS),
}
RF='crates/slip_exec/src/jobserver/refill.rs'
LR=(['-p','slip_exec','--lib'],['refill_tests'],'crates/slip_exec')
LB=(['-p','slip_exec','--lib'],['exit_tests'],'crates/slip_exec')
XJ=(['-p','xtask','--test','jobserver'],[],'xtask')
M.update({
'refill none':([],LR),
'refill: queue not read':([(RF,'    nobody_opened_it(&watch)?;\n','')],LR),
'refill: queue read before the count of processes':([(RF,'    nobody_opened_it(&watch)?;\n',''),(RF,'    nobody_has_it_open(&fifo, holder, proc_dir, step)?;\n','    nobody_opened_it(&watch)?;\n    nobody_has_it_open(&fifo, holder, proc_dir, step)?;\n')],LR),
'refill: overflow is no event':([(RF,'''                any = true;
                overflow |= event.events().contains(ReadFlags::QUEUE_OVERFLOW);''','''                any |= !event.events().contains(ReadFlags::QUEUE_OVERFLOW);
                overflow |= false;''')],LR),
'refill: one listing':([(RF,'''        if new.is_empty() {
            return Ok(());
        }
''','''        if new.is_empty() || listing > 1 {
            return Ok(());
        }
''')],LR),
'refill: by number alone':([(RF,'start: since }','start: since.min(0) }')],LR),
'refill: unreadable is gone':([(RF,'                Err(e) if is_gone(&e) => {}\n                Err(e) => {','                Err(e) if !e.to_string().is_empty() => {}\n                Err(e) => {')],LR),
'refill: vanished is unreadable':([(RF,'                Err(e) if is_gone(&e) => {}\n                Err(e) => {','                Err(e) => {')],LR),
'refill: vanished stops the look':([(RF,'                Err(e) if is_gone(&e) => {}\n                Err(e) => {','                Err(e) if is_gone(&e) => return Ok(()),\n                Err(e) => {')],LR),
'refill: no bound':([(RF,'const MAX_LISTINGS: usize = 200;','const MAX_LISTINGS: usize = 2000;')],LR),
'refill: threads not looked at':([(RF,'    if !any {','    if false {')],LR),
'refill: own process skipped':([(RF,'                Ok(true) if holder','                Ok(true) if p.pid == std::process::id() => the_holder = Some(p),\n                Ok(true) if holder')],LR),
'refill: holder by number alone':([(RF,' && the_holder.is_none() =>',' =>')],LR),
'refill: holder need not have it open':([(RF,'            return match (holder, the_holder) {','            return match (holder.filter(|_| false), the_holder) {')],LR),
'refill: no watch is fine':([(RF,'''    let watch = watch(&fifo).map_err(|e| {
        refusal(&format!("cannot watch the fifo for clients that open it now: {e}"))
    })?;
    step(Step::Watched(&watch));''','''    let Ok(watch) = watch(&fifo) else { let idle = sys::unread(&fifo)?; let added = jobs.saturating_sub(idle); fifo.write_all(&vec![b'+'; added])?; return Ok(RefillReport { idle, added }) };
    step(Step::Watched(&watch));''')],XJ),
'main: no guard':([('xtask/src/main.rs','    let _tokens = slip_exec::jobserver::ReleaseAtExit;\n','')],XJ),
'main: no finish':([('xtask/src/main.rs','slip_exec::signals::finish(run())','run()'),('xtask/src/main.rs','    let _tokens = slip_exec::jobserver::ReleaseAtExit;\n','')],XJ),
'poll: read outside the lock':([(J,'''        let error = match sh.take(&mut st) {''','''        drop(st);
        let mut one = [0u8; 1];
        let early = (&sh.fifo).read(&mut one).is_ok_and(|n| n == 1);
        if early { at(At::Read, &sh); }
        st = sh.lock();
        if early && !st.released { st.held.push(one[0]); }
        let error = match if early { Ok(Some(one[0])) } else { sh.take(&mut st) } {''')],LB),
'poll: blocking read again':([(J,'                let ready = sys::wait_readable(&sh.fifo);\n','''                let ready = (|| { rustix::io::ioctl_fionbio(&sh.fifo, false)?; let mut one = [0u8; 1]; let r = (&sh.fifo).read(&mut one); let mut g = sh.lock(); if r.is_ok() { let _ = sh.give_back(&mut g, one[0]); } drop(g); r.map(|_| ()) })();
''')],LB),
'poll: spins':([(J,'                let ready = sys::wait_readable(&sh.fifo);\n','                let ready = io::Result::Ok(());\n')],LB),
})
