<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Transparent source colour

Assigned to Codex. Opera Specification §§3.7.4–3.7.5, pp.54–55, describes
a zero detector on the 15-bit IPN after palette lookup or linear expansion.
BGND bypasses this detector. The unpacker's transparent-run bit remains
independent. Inhibit the destination write, including framebuffer feedback.
Check a nonzero index resolving to black and index zero resolving to colour.
