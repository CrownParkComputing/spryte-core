# The uninterpolated fast path reads the previous bank, not the current one.
p='crates/core/src/clio/interpolator.rs'
s=open(p).read()
old='''            *out = clio
                .translate_pen(px.current, ClutBank::Current, blue_lsb, transparency)
                .rgb;'''
new='''            *out = clio
                .translate_pen(px.current, ClutBank::Previous, blue_lsb, transparency)
                .rgb; // MUTATION: the wrong double-buffer bank'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
