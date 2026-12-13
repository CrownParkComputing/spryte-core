# The count bit never lights: a voice is always told the channel is empty.
p='crates/core/src/dsp.rs'
s=open(p).read()
old='        let count = u16::from(self.cpu_word.is_some() || self.dma_word.is_some());'
new='        let count = 0u16; // MUTATION: always report an empty channel'
assert old in s
open(p,'w').write(s.replace(old,new,1))
