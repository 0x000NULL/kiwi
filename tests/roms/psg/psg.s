; psg.pce: the HuC6280 PSG against its manual (PB-1 to PB-12). MIT.
;
; The PSG's registers cannot be read back, so this ROM plays a fixed sequence and marks the
; segment playing in SEG (zero page $20); kiwi-test/tests/own_roms.rs listens to each segment:
;   1  channel 1, a square wave, F = 254 (A4, 440.45 Hz, PB-12), every level at its maximum
;   2  the same with R1 (LMAL, RMAL) = 0: silence (PB-10)
;   3  channel 2, a saw, F = 508 (A3, 220 Hz), R5 = $F0: the left side only (PB-4)
;   4  channel 3 in DDA mode holding $1F (PB-5 (3)): the output sits high
;   5  the same holding $00: the output sits low
;   6  channel 5's noise, R7 = $9E (PB-6, PB-9)
;   7  channel 1's square again, bent by the LFO (channel 2 a saw, F2 = 16, FLF = 255,
;      LF CTL 2, channel 2 at R5 = 0 so only channel 1 is heard; PB-6 to PB-8)
;   8  everything off: the end (the result block reads KIWI, status 1)
; Each segment lasts SEG_FRAMES frames.

.INCLUDE "../common/kiwi.inc"

.DEFINE PSG_SEL   $0800
.DEFINE PSG_MAL   $0801
.DEFINE PSG_FLO   $0802
.DEFINE PSG_FHI   $0803
.DEFINE PSG_CTL   $0804
.DEFINE PSG_BAL   $0805
.DEFINE PSG_WAVE  $0806
.DEFINE PSG_NOISE $0807
.DEFINE PSG_LFOF  $0808
.DEFINE PSG_LFOC  $0809

.DEFINE SEG        $20
.DEFINE SEG_FRAMES 30

.BANK 0 SLOT 0
.ORG $0000

.SECTION "psg" FORCE

reset:
    KIWI_START
    jsr lib_vdc_256
    VDC_SET CR, $0008           ; the VBlank interrupt only (the frame clock)
    lda #$05
    sta IRQ_DISABLE
    cli
    ; every channel off and silent
    ldx #5
-   stx PSG_SEL
    stz PSG_CTL
    stz PSG_BAL
    stz PSG_NOISE
    dex
    bpl -
    stz PSG_LFOC
    jsr lib_vsync

    ; ---- 1: channel 1, the square, F = 254 ----
    lda #$FF
    sta PSG_MAL
    lda #0
    ldx #<square
    ldy #>square
    jsr load_wave
    lda #<254
    sta PSG_FLO
    lda #>254
    sta PSG_FHI
    lda #$FF
    sta PSG_BAL
    lda #$9F
    sta PSG_CTL
    lda #1
    jsr segment

    ; ---- 2: R1 = 0 ----
    stz PSG_MAL
    lda #2
    jsr segment

    ; ---- 3: channel 1 off; channel 2, the saw, F = 508, the left side only ----
    lda #$FF
    sta PSG_MAL
    stz PSG_SEL
    stz PSG_CTL
    lda #1
    ldx #<saw
    ldy #>saw
    jsr load_wave
    lda #<508
    sta PSG_FLO
    lda #>508
    sta PSG_FHI
    lda #$F0
    sta PSG_BAL
    lda #$9F
    sta PSG_CTL
    lda #3
    jsr segment

    ; ---- 4, 5: channel 2 off; channel 3 in DDA mode (PB-5 (3)) ----
    stz PSG_CTL
    lda #2
    sta PSG_SEL
    lda #$40                    ; DDA, not on: the address resets
    sta PSG_CTL
    stz PSG_WAVE
    lda #$FF
    sta PSG_BAL
    lda #$DF                    ; on + DDA, AL $1F
    sta PSG_CTL
    lda #$1F
    sta PSG_WAVE
    lda #4
    jsr segment
    stz PSG_WAVE
    lda #5
    jsr segment

    ; ---- 6: channel 3 off; channel 5's noise ----
    stz PSG_CTL
    lda #4
    sta PSG_SEL
    lda #$FF
    sta PSG_BAL
    lda #$9E
    sta PSG_NOISE
    lda #$9F
    sta PSG_CTL
    lda #6
    jsr segment

    ; ---- 7: channel 5 off; channel 1's square bent by the LFO ----
    stz PSG_CTL
    stz PSG_NOISE
    lda #1
    sta PSG_SEL
    stz PSG_CTL
    lda #<16
    sta PSG_FLO
    lda #>16
    sta PSG_FHI
    stz PSG_BAL                 ; channel 2 is not heard
    lda #$9F
    sta PSG_CTL
    stz PSG_SEL
    lda #$FF
    sta PSG_BAL
    lda #$9F
    sta PSG_CTL                 ; channel 1: the square, still F = 254
    lda #255
    sta PSG_LFOF
    lda #$02
    sta PSG_LFOC
    lda #7
    jsr segment

    ; ---- 8: the end ----
    stz PSG_LFOC
    ldx #5
-   stx PSG_SEL
    stz PSG_CTL
    dex
    bpl -
    lda #8
    sta.b SEG
    KIWI_DONE 1
main:
    bra main

; SEG = A, then SEG_FRAMES frames.
segment:
    sta.b SEG
    ldx #SEG_FRAMES
-   phx
    jsr lib_vsync
    plx
    dex
    bne -
    rts

; Channel A's waveform from the 32 bytes at Y:X (PB-5 (2): DDA on then off resets the address).
load_wave:
    sta PSG_SEL
    stx.b ZP_PTR
    sty.b ZP_PTR+1
    lda #$40
    sta PSG_CTL
    stz PSG_CTL
    ldy #0
-   lda (ZP_PTR),y
    sta PSG_WAVE
    iny
    cpy #32
    bne -
    rts

square:
    .db 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31
    .db 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
saw:
    .db 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    .db 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31

irq1:
    jmp lib_irq1_count

irq2:
timer:
nmi:
    stz IRQ_STATUS
    rti

.INCLUDE "../common/lib.s"
.INCLUDE "../common/font.inc"

.ENDS

.ORG $1FF6
.SECTION "vectors" FORCE
    .dw irq2, irq1, timer, nmi, reset
.ENDS
