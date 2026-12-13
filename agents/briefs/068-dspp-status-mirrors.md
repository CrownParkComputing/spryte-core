<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# FIFO status follows the ETI mirror

Assigned implementer: Codex, 2026-11-28. No other emulator implementation
consulted. Inputs: the current project and its approved hardware corpus.

WO 94/16383, printed p.15, assigns input FIFO status to 0D0h–0DEh and
output FIFO status to 0E0h–0E3h. Printed p.17, lines 10–13, makes
000h–07Fh equivalent to 080h–0FFh. Preserve the explicit non-consuming
070h–07Eh FIFO window on printed p.16.

The current classifier mirrors noise, semaphore and counter locations,
but not FIFO status. Apply the same documented ETI mirror to status
locations 050h–05Eh and 060h–063h. Reuse the status implementation;
do not introduce another FIFO, consume a sample or change status layout.

Test both address ranges and the arithmetic operand data port. Keep
peek reads non-consuming. This is a documented address-decoding correction;
no particular title is assumed to use the aliases and no physical trace
is available.
