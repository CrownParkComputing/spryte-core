p='crates/core/src/memory.rs'
s=open(p).read()
old='''            if boundary[number] {
                *slot = WALK_PAGE;
                continue;
            }'''
new='''            if boundary[number] {
                // MUTATION: pretend a page with a window edge in it has one answer.
            }'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
