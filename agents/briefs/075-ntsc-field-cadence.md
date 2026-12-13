<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Nominal NTSC field cadence

Assigned to Codex. Opera Specification §2.2 sets NTSC V25M to 24.5454 MHz
with 1560 vicks per H. Section 2.5 specifies external AMY sync and a CLIO
V-counter reload to four. Section 3.2.3 describes alternating NTSC fields
with a half-line offset. Within the existing whole-line approximation,
schedule V sync after 262 and 263 horizontal periods per pair. The CLIO
reload value and writable VCNT are independent of elapsed line count.
Exercise multiple field pairs on the board, including a rejected V sync.
