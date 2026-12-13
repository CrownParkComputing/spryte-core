# Every status address answers for channel 0: the per-channel window collapses.
p='crates/core/src/dsp.rs'
s=open(p).read()
old='''            return Some(Target::FifoStatus(
                (addr - offsets::FIFO_STATUS_FIRST) as usize,'''
new='''            return Some(Target::FifoStatus(
                0 * (addr - offsets::FIFO_STATUS_FIRST) as usize, // MUTATION: one channel for all'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
