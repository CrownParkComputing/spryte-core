# The three CLUT outputs are published in the wrong channel order.
p='crates/core/src/clio/interpolator.rs'
s=open(p).read()
old='''            *out = clio
                .translate_pen(px.current, ClutBank::Current, blue_lsb, transparency)
                .rgb;
        }
        return Ok(());'''
new='''            *out = clio
                .translate_pen(px.current, ClutBank::Current, blue_lsb, transparency)
                .rgb;
            out.swap(0, 2); // MUTATION: red and blue exchanged
        }
        return Ok(());'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
