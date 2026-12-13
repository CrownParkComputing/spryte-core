# The underflow flag sits at bit 5 (End-Of-Data) instead of bit 4.
p='crates/core/src/dsp.rs'
s=open(p).read()
old='        count | (u16::from(self.underflow) << 4)'
new='        count | (u16::from(self.underflow) << 5) // MUTATION: wrong bit'
assert old in s
open(p,'w').write(s.replace(old,new,1))
