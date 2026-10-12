; hello.pce: Kiwi's first test ROM and the apps' golden (MIT).
;
; Sets up the VDC for a 256 x 240 picture, loads Kiwi's font, writes "HELLO, KIWI!" and a frame
; counter, turns on the background and the VBlank interrupt, and loops: each frame the VBlank
; handler counts, and the main loop writes the count in hex. Expected: the result block reads
; "KIWI", status 1, and the frame count follows the frames run.

.INCLUDE "../common/kiwi.inc"

.DEFINE FONT_VRAM $1000        ; tile $100 = ASCII $20
.DEFINE TEXT_ROW  12
.DEFINE COUNT_ROW 14

.BANK 0 SLOT 0
.ORG $0000

.SECTION "hello" FORCE

reset:
    KIWI_START
    jsr vdc_init
    jsr vce_init
    jsr load_font
    jsr clear_bat

    ; "HELLO, KIWI!" centred on TEXT_ROW, in palette 0
    lda #<(TEXT_ROW * 32 + 10)
    ldx #>(TEXT_ROW * 32 + 10)
    jsr set_mawr
    ldy #0
-   lda hello_text.w,y
    beq +
    jsr put_char
    iny
    bra -
+
    ; "FRAME" on COUNT_ROW, in palette 1 (the seed red)
    lda #<(COUNT_ROW * 32 + 11)
    ldx #>(COUNT_ROW * 32 + 11)
    jsr set_mawr
    ldy #0
-   lda frame_text.w,y
    beq +
    jsr put_char_red
    iny
    bra -
+
    ; display: background on, VBlank interrupt on; the VDC's IRQ1 enabled
    VDC_SET CR, $0088
    lda #$05
    sta IRQ_DISABLE
    KIWI_DONE 1
    cli

main:
    lda.b R_FRAMES
-   cmp.b R_FRAMES
    beq -
    jsr show_count
    bra main

; The frame count as four hex digits after "FRAME ".
show_count:
    lda #<(COUNT_ROW * 32 + 17)
    ldx #>(COUNT_ROW * 32 + 17)
    jsr set_mawr
    lda.b R_FRAMES+1
    jsr put_hex
    lda.b R_FRAMES
    jsr put_hex
    rts

put_hex:
    pha
    lsr a
    lsr a
    lsr a
    lsr a
    jsr put_digit
    pla
    and #$0F
put_digit:
    tax
    lda hex_digits.w,x
    jmp put_char

; MAWR = X:A
set_mawr:
    st0 #MAWR
    sta.w VDC_LO
    stx.w VDC_HI
    st0 #VWR
    rts

; Writes the BAT entry for ASCII A in palette 0 (tile $100 + A - $20).
put_char:
    sec
    sbc #$20
    sta.w VDC_LO
    lda #$01
    sta.w VDC_HI
    rts

put_char_red:
    sec
    sbc #$20
    sta.w VDC_LO
    lda #$11
    sta.w VDC_HI
    rts

; Every BAT entry to the space tile.
clear_bat:
    lda #0
    tax
    jsr set_mawr
    ldy #4                      ; 4 x 256 entries = 32 x 32
    ldx #0
-   stz.w VDC_LO
    lda #$01
    sta.w VDC_HI
    dex
    bne -
    dey
    bne -
    rts

; 64 glyphs from font_data: plane 0 = the glyph, planes 1-3 clear.
load_font:
    lda #<FONT_VRAM
    ldx #>FONT_VRAM
    jsr set_mawr
    lda #<font_data
    sta.b ZP_PTR
    lda #>font_data
    sta.b ZP_PTR+1
    ldx #64
--  ldy #0
-   lda (ZP_PTR),y
    sta.w VDC_LO
    stz.w VDC_HI
    iny
    cpy #8
    bne -
    ldy #8
-   stz.w VDC_LO
    stz.w VDC_HI
    dey
    bne -
    lda.b ZP_PTR
    clc
    adc #8
    sta.b ZP_PTR
    bcc +
    inc.b ZP_PTR+1
+   dex
    bne --
    rts

vdc_init:
    VDC_SET CR, $0000
    VDC_SET MWR, $0000          ; 32 x 32 characters
    VDC_SET HSR, $0202
    VDC_SET HDR, $041F          ; 32 characters wide
    VDC_SET VPR, $0F02          ; VSW 2, VDS 15
    VDC_SET VDW, $00EF          ; 240 lines
    VDC_SET VCR, $0003
    VDC_SET BXR, $0000
    VDC_SET BYR, $0000
    VDC_SET DCR, $0000
    VDC_SET RCR, $0000
    rts

; Dot clock 5.37 MHz; palette 0: ink and cream; palette 1: ink and seed red; the border ink.
vce_init:
    stz VCE_CR
    stz VCE_CTA_LO
    stz VCE_CTA_HI
    ldx #0
-   lda palette.w,x
    sta VCE_CTW_LO
    inx
    lda palette.w,x
    sta VCE_CTW_HI
    inx
    cpx #palette_end - palette
    bne -
    ; the border: colour $100
    stz VCE_CTA_LO
    lda #$01
    sta VCE_CTA_HI
    lda #<INK
    sta VCE_CTW_LO
    lda #>INK
    sta VCE_CTW_HI
    rts

; 9-bit colours, GGGRRRBBB (branding: Ink 181818, Cream F0E8D8, Red D03828).
.DEFINE INK   %000000000
.DEFINE CREAM %111111110
.DEFINE RED   %001110001

palette:
    .dw INK, CREAM, INK, INK, INK, INK, INK, INK, INK, INK, INK, INK, INK, INK, INK, INK
    .dw INK, RED
palette_end:

irq1:
    pha
    lda.w VDC_AR                  ; status: acknowledges the VDC
    inc.b R_FRAMES
    bne +
    inc.b R_FRAMES+1
+   pla
    rti

irq2:
timer:
nmi:
    stz IRQ_STATUS
    rti

hello_text:
    .db "HELLO, KIWI!", 0
frame_text:
    .db "FRAME", 0
hex_digits:
    .db "0123456789ABCDEF"

.INCLUDE "../common/font.inc"

.ENDS

.ORG $1FF6
.SECTION "vectors" FORCE
    .dw irq2, irq1, timer, nmi, reset
.ENDS
