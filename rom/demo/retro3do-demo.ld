/* SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 */
/* Crown Park Computing's Retro-3DO demonstration ROM, bundled with spryte-core.
 * The image is linked at the ROM aperture; only the authored bytes are kept. */
OUTPUT_FORMAT("elf32-bigarm")
OUTPUT_ARCH(arm)
ENTRY(_start)

SECTIONS
{
    . = 0x03000000;
    .text : {
        KEEP(*(.vectors))
        *(.text*)
        *(.rodata*)
    }
    /DISCARD/ : { *(.ARM.attributes) *(.comment) *(.note*) }
}
