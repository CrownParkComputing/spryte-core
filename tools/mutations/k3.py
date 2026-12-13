# A neighbour is mixed into every pixel even with both interpolators off.
p='crates/core/src/clio/interpolator.rs'
s=open(p).read()
old='''                .rgb;
        }
        return Ok(());'''
new='''                .rgb;
        }
        for x in 1..output.len() {
            output[x] = blend_3_1(output[x], output[x - 1]); // MUTATION
        }
        return Ok(());'''
assert old in s
open(p,'w').write(s.replace(old,new,1))
