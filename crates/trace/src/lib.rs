// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// Golden traces captured from real 3DO hardware.
//
// A trace is a line-oriented text file: easy to capture from a bus analyser
// or a hand-run probe, easy to read in a diff, and stable enough to keep in
// the repository for years. Each line is one operation the hardware was
// asked to perform and, for reads, the value that came back.
//
// The trace format is the integration-test oracle: a routine cannot claim
// status `traced` without a trace file that exercises it, and the harness
//! replays those files against the core.
//
// Authority: docs/hardware/traces.md describes the capture procedure and the
// format. The format itself is this project's own.

use std::fmt;

/// One operation in a trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// A write of `bytes` to `addr`.
    Write { addr: u32, bytes: Vec<u8> },
    /// A read of `len` bytes at `addr`, with the value that was read back.
    Read { addr: u32, bytes: Vec<u8> },
    /// The hardware was allowed to run for `cycles` cycles with nothing else
    /// happening. Used to let timers and counters advance.
    Idle { cycles: u64 },
}

/// A named sequence of operations, with the provenance of the capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    pub name: String,
    pub device: String,
    pub captured: Option<String>,
    pub source: Option<String>,
    pub ops: Vec<Op>,
}

/// A trace file that could not be read.
#[derive(Debug)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

fn hex_bytes(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err(format!("hex value {s:?} has an odd number of digits"));
    }
    (0..s.len() / 2)
        .map(|i| {
            u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)
                .map_err(|_| format!("{s:?} is not hexadecimal"))
        })
        .collect()
}

impl Trace {
    /// Parse a trace from its text form.
    pub fn parse(text: &str) -> Result<Trace, ParseError> {
        let mut name = String::new();
        let mut device = String::new();
        let mut captured = None;
        let mut source = None;
        let mut ops = Vec::new();

        for (index, raw) in text.lines().enumerate() {
            let number = index + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split_whitespace();
            let kind = fields.next().unwrap_or_default();
            let fail = |message: String| ParseError {
                line: number,
                message,
            };

            match kind {
                "device" => {
                    device = fields.collect::<Vec<_>>().join(" ");
                }
                "name" => {
                    name = fields.collect::<Vec<_>>().join(" ");
                }
                "captured" => {
                    captured = Some(fields.collect::<Vec<_>>().join(" "));
                }
                "source" => {
                    source = Some(fields.collect::<Vec<_>>().join(" "));
                }
                "op" => {
                    let what = fields
                        .next()
                        .ok_or_else(|| fail("op needs a kind".into()))?;
                    match what {
                        "w" | "r" => {
                            let addr = fields
                                .next()
                                .ok_or_else(|| fail("op needs an address".into()))?
                                .trim_start_matches("0x");
                            let addr = u32::from_str_radix(addr, 16)
                                .map_err(|_| fail("address is not hexadecimal".into()))?;
                            let count = fields
                                .next()
                                .ok_or_else(|| fail("op needs a byte count".into()))?
                                .parse::<usize>()
                                .map_err(|_| fail("byte count is not a number".into()))?;
                            let value =
                                hex_bytes(&fields.collect::<Vec<_>>().join("")).map_err(|m| {
                                    ParseError {
                                        line: number,
                                        message: m,
                                    }
                                })?;
                            if value.len() != count {
                                return Err(fail(format!(
                                    "byte count {count} does not match {} bytes of value",
                                    value.len()
                                )));
                            }
                            ops.push(if what == "w" {
                                Op::Write { addr, bytes: value }
                            } else {
                                Op::Read { addr, bytes: value }
                            });
                        }
                        "i" => {
                            let cycles = fields
                                .next()
                                .ok_or_else(|| fail("idle op needs a cycle count".into()))?
                                .parse::<u64>()
                                .map_err(|_| fail("cycle count is not a number".into()))?;
                            ops.push(Op::Idle { cycles });
                        }
                        other => return Err(fail(format!("unknown op kind {other:?}"))),
                    }
                }
                other => return Err(fail(format!("unknown directive {other:?}"))),
            }
        }

        Ok(Trace {
            name,
            device,
            captured,
            source,
            ops,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# a comment
device Panasonic FZ-1
name clio.reset
captured 2026-11-21T10:00:00Z
op w 0x00c00000 4 deadbeef
op r 0x00c00000 4 00000000
op i 64
";

    #[test]
    fn parses_a_trace() {
        let trace = Trace::parse(SAMPLE).expect("parses");
        assert_eq!(trace.name, "clio.reset");
        assert_eq!(trace.device, "Panasonic FZ-1");
        assert_eq!(trace.ops.len(), 3);
        assert_eq!(
            trace.ops[0],
            Op::Write {
                addr: 0x00c0_0000,
                bytes: vec![0xde, 0xad, 0xbe, 0xef]
            }
        );
        assert_eq!(trace.ops[2], Op::Idle { cycles: 64 });
    }

    #[test]
    fn rejects_a_bad_address() {
        let bad = "op w 0xzz 4 deadbeef\n";
        assert!(Trace::parse(bad).is_err());
    }

    #[test]
    fn rejects_odd_hex() {
        let bad = "op r 0x00c00000 4 abc\n";
        assert!(Trace::parse(bad).is_err());
    }
}
