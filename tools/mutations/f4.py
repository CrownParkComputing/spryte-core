# Feeding the channel leaves the stale underflow flag standing.
p='crates/core/src/dsp.rs'
s=open(p).read()
old='        self.underflow = false;'
new='        // MUTATION: the flag outlives the condition it reports.'
assert old in s
open(p,'w').write(s.replace(old,new,1))
