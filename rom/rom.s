@ SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
@ Project-owned demonstration, ARMv3 instructions only; no Thumb/BX/halfword ops.
.syntax unified
.arm
.text
.global _start
.equ ROM_ADDR, 0x03000000
.equ CLIO,     0x03400000
.equ MADAM,    0x03300000
.equ RESULT,   0x00001000
.equ PAD_IN,   0x00002000
.equ PAD_OUT,  0x00002100
.equ VDL,      0x00200800
.equ CCB,      0x00200a00
.equ SOURCE,   0x00201000
.equ FRAME,    0x00210000
.equ PASS,     0x50415353
.equ FAIL,     0x4641494c
.equ MAGIC,    0x524f4d21

@ //! Authority: ARM60 datasheet (Zarlink), 4.3 (B/BL), 4.7 (PC+8).
@ LLVM emits R_ARM_CALL even for local BL labels. Encode this ARMv3 instruction
@ with a same-section difference so objcopy needs no linker or relocation.
.macro call target
    .word 0xeb000000 | (((\target - . - 8) >> 2) & 0x00ffffff)
.endm

@ //! Authority: Opera Hardware Specification, 6.1.2; ARM60 datasheet, 3.4.
@ Absolute vector destinations work both at the reset overlay and ROM_ADDR.
_start:
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    ldr pc, [pc, #20]
    ldr pc, [pc, #16]
    ldr pc, [pc, #12]
    ldr pc, [pc, #8]
    ldr pc, [pc, #4]
    ldr pc, [pc, #0]
    .word ROM_ADDR + (.Lboot - _start)
    .word ROM_ADDR + (.Lexception - _start)
    .org 0x40
@ Project ABI, deliberately chosen by Brief 022: no corpus diagnostic format.
    .word 0x524f4d31, ROM_ADDR, RESULT, MAGIC
    .word VDL, CCB, SOURCE, FRAME
    .word ROM_ADDR + (.Ldsp - _start), (.Ldsp_end - .Ldsp)
    .word ROM_ADDR + (.Lfont - _start), ROM_ADDR + (.Lhalt - _start)
    .asciz "SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0"
    .balign 4

@ //! Authority: Opera Hardware Specification, 6.1.2; Hardware Addresses,
@ 2.1 pp.7,9-10. FZ-1 discrete MADAM/CLIO; accept RED/GREEN/PREEN IDs.
@ Service manual gives part numbers, not colour IDs. Board-to-colour mapping
@ needs silicon identification. No ANVIL/BLUE layout is silently substituted.
@ Complete AMY/refresh/memory timing setup is absent from the corpus. Assume
@ reset-released timing generators and valid memory timing; no BIOS is called.
.Lboot:
    @ ARM60 datasheet 4.5, Fig.15: immediate MSR writes flags only.
    @ Set control through the documented full-register (flags+control) form.
    mrs r0, cpsr
    bic r0, r0, #0x1f
    orr r0, r0, #0xd3
    msr cpsr_fc, r0
    ldr r8, =CLIO
    ldr r9, =RESULT
    ldr r10, =MADAM
    mov r11, #0
    mov r12, #0
    ldr r4, [r10]
    ldr r0, =0x01010000
    cmp r4, r0
    beq .Lred
    add r0, r0, #1
    cmp r4, r0
    beq .Lred
    ldr r0, =0x01020000
    cmp r4, r0
    beq .Lgreen
    ldr r0, =0x01021000
    cmp r4, r0
    beq .Lgreen
    ldr r0, =0x01022000
    cmp r4, r0
    bne .Lunsupported
.Lgreen:
    mov r0, #0x29
    str r0, [r10, #4]              @ 2 x 1 MiB DRAM, 1 MiB VRAM.
    mov r0, #0
    str r0, [r10, #8]
    b .Lsettle
.Lred:
    mov r0, #0x29
    str r0, [r10, #8]
.Lsettle:
    @ Corpus has no calibrated ARM-loop timing or complete AMY cold-start recipe.
    @ Conservative software delay: 2^20 iterations, not a measured time claim.
    mov r0, #0x100000
.Ldelay:
    subs r0, r0, #1
    bne .Ldelay
    mov r0, #0
    str r0, [r0]                   @ Drop reset ROM overlay before DRAM probe.
    @ Eight separated reads per populated bank, per 6.1.2.
    mov r1, #0
    mov r2, #8
.Lprime:
    ldr r3, [r1]
    add r3, r1, #0x100000
    ldr r3, [r3]
    ldr r3, =0x00200000
    ldr r3, [r3, r1]
    add r1, r1, #0x4000
    subs r2, r2, #1
    bne .Lprime
    @ Hardware Addresses 2.3 p.21: CBR on both VRAM sets, per 6.1.2.
    ldr r1, =0x03206000
    mov r0, #0
    str r0, [r1]
    str r0, [r1, #0x800]
    ldr sp, =0x00010000
    mov r0, #0
    mov r1, r9
    mov r2, #32
.Lclear_result:
    str r0, [r1], #4
    subs r2, r2, #1
    bne .Lclear_result
    str r4, [r9, #20]

@ //! Authority: Brief 022, rom.self_test step 1; Opera Specification,
@ 2.3.0.0 (big-endian byte/word access); ARM60 datasheet, 4.4 and 4.7.
.Lmemory:
    mov r0, #1
    str r0, [r9, #28]
    ldr r0, =MAGIC
    str r0, [r9, #4]
    ldr r1, [r9, #4]
    cmp r0, r1
    bne .Lmemory_bad
    ldrb r1, [r9, #4]
    cmp r1, #0x52
    bne .Lmemory_bad
    ldrb r1, [r9, #7]
    cmp r1, #0x21
    bne .Lmemory_bad
    orr r12, r12, #1
    ldr r0, =ROM_ADDR
    mov r1, #0
    mov r2, #10
    call .Lcopy                  @ Exception vectors survive dropping the overlay.
    call .Lclio
    call .Ldraw
    call .Laudio
    call .Lpad
    call .Lreport
.Lhalt:
    mov r0, #11
    str r0, [r8, #0x2c]            @ Service watchdog while result stays stable.
    b .Lhalt
.Lmemory_bad:
    mov r11, #1
    str r11, [r9, #8]
    ldr r0, =FAIL
    str r0, [r9]
    ldr r0, =0xbad00001
    b .Lfatal
.Lunsupported:
    ldr r0, =0xbad00020
    b .Lfatal

@ //! Authority: Hardware Addresses, 2.1 p.7 (safe diagnostic write).
@ If RAM cannot work, an on-screen report cannot be trusted. Repeated safe
@ diagnostic writes are the loud failure signal; harness must time out too.
.Lexception:
    ldr r0, =0xbad0e000
.Lfatal:
    ldr r1, =MADAM
    str r0, [r1]
    b .Lfatal
    .ltorg

@ //! Authority: Hardware Addresses, 2.4 pp.22,24,27-29,33.
@ Access permissions are honoured. Illegal writes to R registers and reads of
@ W registers have no general specified result. Test W-only SEMAACK through
@ its specified effect in SEMAPHORE, rather than invent a zero/open-bus read.
.Lclio:
    stmdb sp!, {r4-r7, lr}
    mov r0, #2
    str r0, [r9, #28]
    ldr r4, [r8]
    str r4, [r9, #16]
    ldr r0, =0x02010000
    cmp r4, r0
    beq .Lclio_id
    add r0, r0, #1
    cmp r4, r0
    beq .Lclio_id
    ldr r0, =0x02020000
    cmp r4, r0
    beq .Lclio_id
    ldr r0, =0x02022000
    cmp r4, r0
    bne .Lclio_bad
.Lclio_id:
    ldr r0, [r8]
    cmp r0, r4
    bne .Lclio_bad
    mvn r0, #0
    str r0, [r8, #0x204]
    str r0, [r8, #0x20c]          @ Stop all sixteen timers before readback.
    add r5, r8, #0x100
    ldr r6, =0x1357
    ldr r7, =0x2468
    mov r4, #16
.Ltimer:
    str r6, [r5]
    str r7, [r5, #4]             @ Upper sixteen bits MUST be zero on writes.
    ldr r0, [r5]
    cmp r0, r6
    bne .Lclio_bad
    ldr r0, [r5, #4]
    cmp r0, r7
    bne .Lclio_bad
    add r5, r5, #8
    subs r4, r4, #1
    bne .Ltimer
    mov r0, #2
    str r0, [r8, #0x200]         @ Reload enable, decrement remains disabled.
    ldr r1, [r8, #0x204]         @ Both aliases read the control state.
    cmp r1, #2
    bne .Lclio_bad
    str r0, [r8, #0x204]
    ldr r1, [r8, #0x200]
    cmp r1, #0
    bne .Lclio_bad
    mov r0, #0x4000
    str r0, [r8, #0x48]
    ldr r1, [r8, #0x4c]
    tst r1, r0
    beq .Lclio_bad
    str r0, [r8, #0x4c]
    ldr r1, [r8, #0x48]
    tst r1, r0
    bne .Lclio_bad
    ldr r5, =CLIO + 0x17d0
    ldr r0, =0x1234
    str r0, [r5]
    ldr r1, [r5]
    mov r1, r1, lsl #16
    mov r1, r1, lsr #16
    cmp r1, r0
    bne .Lclio_bad
    mov r0, #0
    str r0, [r5, #4]             @ W-only SEMAACK sets ARM ACK bit 17.
    ldr r1, [r5]
    tst r1, #0x20000
    beq .Lclio_bad
    orr r12, r12, #2
    ldmia sp!, {r4-r7, pc}
.Lclio_bad:
    orr r11, r11, #2
    ldmia sp!, {r4-r7, pc}
    .ltorg

@ //! Authority: WO 94/10644, 7.0 Tables 1.0-1.6; WO 94/10643,
@ PPMP Basic Mode; US 5,502,462 Tables 1-6; Hardware Addresses, 2.1 pp.12-13,17.
@ VDL and CCB are separate lists: the cel paints the VDL's framebuffer.
.Ldraw:
    stmdb sp!, {r4-r7, lr}
    mov r0, #3
    str r0, [r9, #28]
    ldr r1, =FRAME
    ldr r2, =38400
    mov r0, #0
.Lclear_frame:
    str r0, [r1], #4
    subs r2, r2, #1
    bne .Lclear_frame
    ldr r1, =SOURCE
    ldr r2, =10240
    ldr r0, =0x00e000e0
.Lfill_source:
    str r0, [r1], #4
    subs r2, r2, #1
    bne .Lfill_source
    ldr r0, =ROM_ADDR + (.Ltitle - _start)
    ldr r1, =SOURCE + 8*640 + 8*2
    call .Ltext
    ldr r0, =ROM_ADDR + (.Lrunning - _start)
    ldr r1, =SOURCE + 20*640 + 8*2
    call .Ltext
    ldr r0, =ROM_ADDR + (.Lccb - _start)
    ldr r1, =CCB
    mov r2, #15
    call .Lcopy
    ldr r0, =ROM_ADDR + (.Lvdl - _start)
    ldr r1, =VDL
    mov r2, #38
    call .Lcopy
    ldr r0, =0x1414
    str r0, [r10, #0x130]        @ Read/write modulo 320.
    ldr r0, =0x00ef013f
    str r0, [r10, #0x134]        @ Last legal Y=239, X=319.
    ldr r0, =FRAME
    str r0, [r10, #0x138]
    str r0, [r10, #0x13c]
    mov r0, #0x20000000
    str r0, [r10, #0x110]        @ B0 from PPMP; B15 forced zero.
    call .Lrender
    cmp r0, #0
    beq .Ldraw_bad
    ldr r1, =FRAME
    ldr r0, [r1]                @ Both vertically adjacent witness pixels.
    ldr r2, =0x00e000e0
    cmp r0, r2
    bne .Ldraw_bad
    orr r12, r12, #4
    b .Ldisplay
.Ldraw_bad:
    orr r11, r11, #4
.Ldisplay:
    ldr r0, =VDL
    str r0, [r10, #0x584]        @ Next CLUT address, not current address.
    mov r0, #0xe5
    str r0, [r8, #0x80]         @ Specification 6.1.2 current ROM sequence.
    call .Lline10
    cmp r0, #0
    beq .Ldisplay_bad
    ldr r0, [r10, #8]
    orr r0, r0, #0x2000
    str r0, [r10, #8]
    call .Lline10               @ Next field, per Specification 6.1.2.
    cmp r0, #0
    beq .Ldisplay_bad
    ldr r0, [r10, #8]
    orr r0, r0, #0x4000
    str r0, [r10, #8]           @ Host owns enhanced-profile presentation scaling.
    ldmia sp!, {r4-r7, pc}
.Ldisplay_bad:
    orr r11, r11, #4
    bic r12, r12, #4
    ldmia sp!, {r4-r7, pc}

@ //! Authority: Opera Specification 6.1.2 (VCNT=10 enable sequence);
@ Hardware Addresses 2.4 p.23 (eleven-bit count, separate F0 flag).
.Lline10:
    mov r1, #0x100000
.Lleave10:
    ldr r0, [r8, #0x34]
    mov r0, r0, lsl #21
    mov r0, r0, lsr #21
    cmp r0, #10
    bne .Lseek10
    subs r1, r1, #1
    bne .Lleave10
    mov r0, #0
    mov pc, lr
.Lseek10:
    ldr r0, [r8, #0x34]
    mov r0, r0, lsl #21
    mov r0, r0, lsr #21
    cmp r0, #10
    moveq r0, #1
    moveq pc, lr
    subs r1, r1, #1
    bne .Lseek10
    mov r0, #0
    mov pc, lr

@ //! Authority: Hardware Addresses, 2.1 pp.12,17; Brief 022 (bounded wait).
.Lrender:
    ldr r0, =CCB
    str r0, [r10, #0x5a4]
    mov r0, #0
    str r0, [r10, #0x100]
    mov r1, #0x100000
.Lrender_wait:
    ldr r0, [r10, #0x28]
    tst r0, #0x10
    moveq r0, #1
    moveq pc, lr
    subs r1, r1, #1
    bne .Lrender_wait
    str r0, [r10, #0x104]        @ Stop before changing a potentially live source.
    mov r0, #0
    mov pc, lr

@ //! Authority: ARM60 datasheet, 4.7; Brief 022 (chosen asset placement).
.Lcopy:
    ldr r3, [r0], #4
    str r3, [r1], #4
    subs r2, r2, #1
    bne .Lcopy
    mov pc, lr
    .ltorg

@ //! Authority: WO 94/16383 pp.16-17,22,29,34,41 and Appendix I;
@ Hardware Addresses, 2.4 pp.22,33-34; Opera Specification, 3.13.1,3.13.5.
@ Upload packed big-endian pairs using word stores, never ARMv4 STRH.
@ FZ-1 service supplement lists X200=16.9344 MHz. Choose /6 then /64,
@ start=1, rising edge, WS=0 left. Serializer phase needs a board capture.
.Laudio:
    stmdb sp!, {r4-r7, lr}
    mov r0, #4
    str r0, [r9, #28]
    mov r0, #0
    str r0, [r8, #0x24]
    @ Hardware Addresses 2.4 p.26: B1 high/output allows sound on boards
    @ using that pad; the map also labels it unused on later hardware.
    mov r0, #0x22
    str r0, [r8, #0x84]
    mov r0, #0
    ldr r5, =CLIO + 0x17fc
    str r0, [r5]
    ldr r0, =ROM_ADDR + (.Ldsp - _start)
    add r1, r8, #0x1800
    mov r2, #6
    call .Lcopy
    mov r0, #0
    add r2, r8, #0x3000
    str r0, [r2]               @ Define the sample before starting DSP execution.
    mov r0, #1
    str r0, [r5]
    str r0, [r5, #-20]           @ DSPPRST1, 568-tick reset.
    ldr r0, =0xa002011f
    str r0, [r8, #0x24]
    mov r4, #2048
    ldr r6, [r8, #0x34]
    mov r6, r6, lsl #21
    mov r6, r6, lsr #21
.Laudio_sample:
    tst r4, #16
    mov r7, #0x1000
    rsbeq r7, r7, #0
    mov r0, r7, lsl #16
    add r2, r8, #0x3000
    str r0, [r2]               @ EI0 sample, EI1 zero.
    mov r7, r0, lsr #16
    call .Lecho
    cmp r0, #0
    beq .Laudio_bad
    mov r1, #0x100000
.Laudio_line:
    ldr r0, [r8, #0x34]
    mov r0, r0, lsl #21
    mov r0, r0, lsr #21
    cmp r0, r6
    bne .Laudio_next
    subs r1, r1, #1
    bne .Laudio_line
    b .Laudio_bad
.Laudio_next:
    mov r6, r0
    subs r4, r4, #1
    bne .Laudio_sample
    orr r12, r12, #8
    b .Laudio_silence
.Laudio_bad:
    orr r11, r11, #8
.Laudio_silence:
    mov r7, #0
    add r2, r8, #0x3000
    str r7, [r2]
    call .Lecho
    cmp r0, #0
    orreq r11, r11, #8
    biceq r12, r12, #8
    mov r0, #0
    str r0, [r5]
    str r0, [r8, #0x24]
    ldmia sp!, {r4-r7, pc}

@ //! Authority: Hardware Addresses, 2.4 pp.33-34 (packed Quick-Out reads).
@ Echo proves execution of DSP moves, not analog sound or FIFO consumption.
.Lecho:
    mov r1, #0x100000
    add r2, r8, #0x3800
.Lecho_wait:
    ldr r0, [r2]
    mov r0, r0, lsr #16
    cmp r0, r7
    moveq r0, #1
    moveq pc, lr
    subs r1, r1, #1
    bne .Lecho_wait
    mov r0, #0
    mov pc, lr
    .ltorg

@ //! Authority: Opera Specification, 3.18.1-2,3.19-3.19.2;
@ Hardware Addresses, 2.1 p.17; WO 94/10636 pp.18,22-24.
@ Capture 60 words, discard first garbage word, display next word unchanged.
@ Patent's eight-input joystick is not a specified FZ-1 16-bit pad format:
@ do not invent button IDs, LSB/MSB reconciliation, or a disconnected-pad code.
.Lpad:
    stmdb sp!, {r4-r7, lr}
    mov r0, #5
    str r0, [r9, #28]
    ldr r1, =PAD_IN
    ldr r2, =PAD_OUT
    mov r3, #60
    mov r0, #0
.Lpad_zero:
    str r0, [r1], #4
    str r0, [r2], #4
    subs r3, r3, #1
    bne .Lpad_zero
    ldr r0, =PAD_IN
    str r0, [r10, #0x570]
    ldr r0, =PAD_OUT
    str r0, [r10, #0x578]
    ldr r0, [r10, #8]
    orr r0, r0, #0x8000
    str r0, [r10, #8]
    mov r0, #(59 << 2)          @ count-1 in register data bits 23:2.
    str r0, [r10, #0x574]       @ Length write arms this field's transfer.
    mov r1, #0x100000
.Lpad_wait:
    ldr r0, [r10, #0x574]
    tst r0, #0x800000
    bne .Lpad_done
    subs r1, r1, #1
    bne .Lpad_wait
    orr r11, r11, #16
    b .Lpad_stop
.Lpad_done:
    ldr r1, =PAD_IN + 4
    ldr r0, [r1]
    str r0, [r9, #24]
    orr r12, r12, #16
.Lpad_stop:
    @ Last outgoing word is still shifting (3.19). Never rearm. Leave PLAYXEN
    @ enabled through halt; length underflow prevents another DMA transaction.
    ldmia sp!, {r4-r7, pc}

@ //! Authority: Brief 022, rom.self_test step 6 (chosen diagnostic ABI).
@ Draw the final line through the same cel engine. A broken raster cannot
@ display its own failure; DRAM status and safe diagnostic writes remain.
.Lreport:
    stmdb sp!, {r4-r7, lr}
    mov r0, #6
    str r0, [r9, #28]
    ldr r0, =ROM_ADDR + (.Lpass - _start)
    cmp r11, #0
    ldrne r0, =ROM_ADDR + (.Lfail - _start)
    ldr r1, =SOURCE + 20*640 + 8*2
    call .Ltext
    add r0, r9, #64
    ldr r1, =0x50414420         @ "PAD ", followed by eight hex digits.
    str r1, [r0]
    ldr r1, [r9, #24]
    add r2, r0, #4
    mov r3, #8
.Lhex:
    mov r4, r1, lsr #28
    cmp r4, #10
    addlo r4, r4, #48
    addhs r4, r4, #55
    strb r4, [r2], #1
    mov r1, r1, lsl #4
    subs r3, r3, #1
    bne .Lhex
    mov r4, #0
    strb r4, [r2]
    ldr r1, =SOURCE + 36*640 + 8*2
    call .Ltext
    call .Lrender
    cmp r0, #0
    beq .Lreport_video_bad
    @ Compare a pair of final-text pixels that differ between RUN and PASS/FAIL.
    ldr r1, =SOURCE + 24*640 + 10*2
    ldr r2, [r1]
    mov r2, r2, lsr #16
    ldr r3, [r1, #640]
    mov r3, r3, lsr #16
    orr r2, r3, r2, lsl #16
    ldr r1, =FRAME + 12*1280 + 10*4
    ldr r3, [r1]
    cmp r2, r3
    beq .Lpublish
.Lreport_video_bad:
    orr r11, r11, #4
    bic r12, r12, #4
    ldr r0, =ROM_ADDR + (.Lfail - _start)
    ldr r1, =SOURCE + 20*640 + 8*2
    call .Ltext
    call .Lrender              @ One bounded retry to show FAIL if engine recovers.
.Lpublish:
    str r11, [r9, #8]
    str r12, [r9, #12]
    ldr r0, =PASS
    cmp r11, #0
    ldrne r0, =FAIL
    str r0, [r10]              @ Safe diagnostic output, before publication.
    str r0, [r9]               @ Commit result last. No further result writes.
    ldmia sp!, {r4-r7, pc}

@ //! Authority: Brief 022 (original 5x7 glyphs); ARM60 datasheet, 4.7.
@ Source is ordinary linear 16-bit cel pixels; use two byte stores on ARMv3.
@ Characters outside the ROM's own ASCII 32..90 messages are never supplied.
.Ltext:
    stmdb sp!, {r4-r7, lr}
.Lcharacter:
    ldrb r2, [r0], #1
    cmp r2, #0
    beq .Ltext_done
    sub r2, r2, #32
    ldr r3, =ROM_ADDR + (.Lfont - _start)
    add r3, r3, r2, lsl #3
    mov r4, r1
    mov r5, #7
.Lglyph_row:
    ldrb r2, [r3], #1
    mov r6, #16
    mov r7, r4
.Lglyph_pixel:
    tst r2, r6
    movne lr, #0x7f
    moveq lr, #0
    strb lr, [r7], #1
    movne lr, #0xff
    moveq lr, #0xe0
    strb lr, [r7], #1
    movs r6, r6, lsr #1
    bne .Lglyph_pixel
    add r4, r4, #640
    subs r5, r5, #1
    bne .Lglyph_row
    add r1, r1, #12
    b .Lcharacter
.Ltext_done:
    ldmia sp!, {r4-r7, pc}
    .ltorg

@ //! Authority: WO 94/10644, 7.0 Tables 1.0-1.6; SDK hardware.h CCB/PRE.
@ Literal source selected by PACKED=0. Patent reserves PRE0 bit31, whereas
@ SDK calls it PRE0_LITERAL: leave it zero, following patent's hardware table.
.Lccb:
    .word 0x7f660030, 0, SOURCE, 0, 0, 0
    .word 0x00100000, 0, 0, 0x00010000, 0, 0
    .word 0x1f001f00, ((64-1)<<6)|0x16, ((160-2)<<16)|0x1000|(320-1)

@ //! Authority: US 5,502,462 Tables 1-6, cols.18,20; SDK hardware.h VDL.
@ Single VLCB spans 240 lines (239 additional), self-link, 34 optional words.
@ No interpolation; a linear 32-entry CLUT. Host enhanced profile may scale.
.Lvdl:
    .word 0x0021c4ef, FRAME, FRAME, VDL
    .set pen, 0
    .rept 32
    .word (pen<<24) | (((pen<<3)|(pen>>2))*0x010101)
    .set pen, pen+1
    .endr
    .word 0xc0000020, 0xe0000000

@ //! Authority: WO 94/16383 Fig.7, pp.16-17,29,34,41; Appendix I p.52.
@ MOVE direct=110 in bits12:10; operand=EI0; JUMP=001. No guessed SLEEP,
@ RMAP or super-special opcode. Branch delay slot also jumps to the idle loop.
.Ldsp:
    .short 0x9900, 0x8000       @ IRAM100 = EI0, latch one coherent stereo sample.
    .short 0x9beb, 0xf000       @ AUDLOCK = 0x8000 (left-justified immediate).
    .short 0x9bfe, 0x8100       @ Left = latched sample.
    .short 0x9bff, 0x8100       @ Right = latched sample.
    .short 0x9b00, 0x8100       @ Quick-Out0 = latched sample, execution witness.
    .short 0x840a, 0x840a       @ Idle until audio-synchronised reset.
.Ldsp_end:
.Ltitle:   .asciz "ROM TEST"
.Lrunning: .asciz "RUN "
.Lpass:    .asciz "PASS"
.Lfail:    .asciz "FAIL"
.balign 4
.Lfont:
    .include "font.inc"
@ Chosen image size; corpus does not prescribe this project's ROM capacity.
    .org 0x10000, 0xff
