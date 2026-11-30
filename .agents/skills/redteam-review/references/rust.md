# Rust Red-Team Audit Checklist

Apply these checks when reviewing Rust code:

- **Unjustified `.clone()` / allocations:** Flag `.clone()`, `.to_vec()`, or
  `.to_string()` inside hot loops or borrowed read paths unless required by
  ownership and accounted for in resource bounds.
- **Length-before-allocation order:** Flag any allocation sized from an
  external/wire/disk length prefix (`Vec::with_capacity(len)`, buffer reads)
  before validating `len <= MAX_BOUND` and available input length.
- **Panic & crash surface:** Flag `.unwrap()`, `.expect()`, `panic!()`,
  `todo!()`, `unimplemented!()`, integer overflow/underflow in unchecked math,
  and direct slice indexing (`s[i]`) where out-of-bounds input is possible.
- **Async & lock hazards:** Flag locks held across `.await`, nested locks with
  inconsistent acquisition order, and CPU-heavy or blocking calls (`std::fs`,
  tight loops) inside async tasks without bounded/cooperative yield/stop
  mechanisms.
- **`unsafe` audit:** For every `unsafe` block or `unsafe impl`, check
  documented `// SAFETY:` invariants, alignment, lifetime validity, aliasing
  rules, and whether bounds/init state hold on every path.
- **Serialization & boundary trust:** Flag unvalidated deserialization on
  untrusted inputs, missing bounds on collections/strings, or type drift
  across crate/WS/schema boundaries.