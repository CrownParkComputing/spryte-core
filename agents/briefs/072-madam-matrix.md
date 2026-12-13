<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# MADAM banked 3×3 transform

Assigned to Codex. Use Opera Specification §3.16.1 p.90, Opera Hardware
Addresses pp.18–20 and operamath.h's MulVec3Mat33_F16 declaration. Multiply
the signed 16.16 matrix and vector using full precision before taking the
16.16 output. The nine matrix words occupy three rows at four-word stride.
StartProcess exchanges the CPU and engine banks. Finish the requested MAC in
the submitted bank and let the CPU prepare the following vector in parallel.
Green command 0 only exchanges banks. Green command 2 and Red command 1
perform the 3×3 MAC. Expose the documented Green previous-process status.
Use functional completion until hardware timing is established. Exercise
non-symmetric coefficients, signed fractions, overflow and back-to-back
CPU submissions through the bus. No outside implementation used.
