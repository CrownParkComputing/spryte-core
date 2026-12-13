p='crates/core/src/dsp.rs'
s=open(p).read()
old='''            offsets::AUDLOCK => self.audlock = word & 0x8000 != 0,'''
new='''            offsets::AUDLOCK => self.audlock = word != 0,'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
