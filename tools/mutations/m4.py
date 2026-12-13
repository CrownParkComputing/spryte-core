p='crates/core/src/machine.rs'
s=open(p).read()
old='''                    let [left, right] = self.chips.dsp.audio_output();'''
new='''                    let [left, right] = [0u16, 0u16];'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
