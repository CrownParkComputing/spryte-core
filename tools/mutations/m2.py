p='crates/core/src/machine.rs'
s=open(p).read()
old='''                if self.chips.dsp.audlock() {
                    self.chips.dsp.reset_execution();'''
new='''                if false {
                    self.chips.dsp.reset_execution();'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
