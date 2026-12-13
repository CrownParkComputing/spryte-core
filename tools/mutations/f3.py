# A read of an empty channel does not raise the underflow bit.
p='crates/core/src/dsp.rs'
s=open(p).read()
old='''            // underflow bit is raised (WO 94/16383, printed p.23).
            self.underflow = true;'''
new='''            // MUTATION: an empty read passes unremarked.'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
