; vdc_bg.pce: the HuC6270's background, VRAM access, DMA and raster interrupt against its manual
; (H7-4 to H7-18). MIT.
;
; The screen (the golden): a 64 x 64 character map of striped characters in all 16 palettes,
; scrolled with BXR = 400 / BYR = 8 (so the map's right edge wraps on screen); a raster interrupt
; at display line 120 (RCR = 64 + 120, H7-7) switches to BXR = 4 / BYR = 200 for the rest; the
; display is 30 characters wide (HDW = 29), so the picture's last 16 dots show the border colour
; ($100, H7-18).
;
; Checks (R_FAILED = the first failing):
;   1  VRAM written through VWR reads back through MARR/VRR (H7-5, H7-25)
;   2  CR IW = 01: MAWR steps by 32 (H7-7)
;   3  CR IW = 11: MARR steps by 128 (H7-7)
;   4  a VRAM-VRAM transfer started during display has not happened before VBlank (H7-12:
;      it is "performed during a vertical blanking period")
;   5  after VBlank the 256 words are copied (DESR, SOUR increasing, H7-11)
;   6  DV seen, with DCR bit 1 (H7-4 (e), H7-11)
;   7  one raster interrupt per frame, over 4 frames (H7-7)

.INCLUDE "../common/kiwi.inc"

.DEFINE SEEN     $0E
.DEFINE RASTERS  $0D     ; raster interrupts counted
.DEFINE FRAME_RR $0C     ; raster interrupts in the last frame
.DEFINE RR_NOW   $0B     ; raster interrupts in this frame so far

.BANK 0 SLOT 0
.ORG $0000

.SECTION "vdc_bg" FORCE

reset:
    KIWI_START
    lda #1
    sta.b CHECK_NO
    jsr lib_vdc_256
    jsr lib_vce_5mhz
    jsr palettes

    ; ---- 1: write $1234, $5678 at $2000, read them back ----
    VDC_SET MAWR, $2000
    st0 #VWR
    st1 #$34
    st2 #$12
    st1 #$78
    st2 #$56
    VDC_SET MARR, $2000
    st0 #VWR
    lda.w VDC_LO
    cmp #$34
    bne +
    lda.w VDC_HI
    cmp #$12
    bne +
    lda.w VDC_LO
    cmp #$78
    bne +
    lda.w VDC_HI
    cmp #$56
+   jsr lib_check

    ; ---- 2: IW = 01 (+32): two writes land at $2010 and $2030 ----
    VDC_SET CR, $0800
    VDC_SET MAWR, $2010
    st0 #VWR
    st1 #$AA
    st2 #$01
    st1 #$BB
    st2 #$02
    VDC_SET CR, $0000
    VDC_SET MARR, $2030
    st0 #VWR
    lda.w VDC_LO
    cmp #$BB
    bne +
    lda.w VDC_HI
    cmp #$02
+   jsr lib_check

    ; ---- 3: IW = 11 (+128): reads from $2010 step to $2090 ----
    VDC_SET MAWR, $2090
    st0 #VWR
    st1 #$CC
    st2 #$03
    VDC_SET CR, $1800
    VDC_SET MARR, $2010
    st0 #VWR
    lda.w VDC_LO                ; $2010
    lda.w VDC_HI                ; next: $2090
    lda.w VDC_LO
    cmp #$CC
    bne +
    lda.w VDC_HI
    cmp #$03
+   php
    VDC_SET CR, $0000
    plp
    jsr lib_check

    ; ---- the map: font, the striped characters, the BAT ----
    jsr lib_font
    lda #$00
    ldx #$18
    jsr lib_mawr
    tia bg_tiles, VDC_LO, bg_tiles_end - bg_tiles
    VDC_SET MWR, $0050          ; 64 x 64 characters
    jsr fill_bat
    ; DMA source: 256 words $2100-$21FF = $AB00 + n
    lda #$00
    ldx #$21
    jsr lib_mawr
    ldx #0
-   stx.w VDC_LO
    lda #$AB
    sta.w VDC_HI
    inx
    bne -

    ; ---- display on: HDW 29, BXR/BYR top, RCR, VBlank and raster interrupts ----
    VDC_SET HDR, $041D
    VDC_SET RCR, 64 + 120
    VDC_SET BXR, 400
    VDC_SET BYR, 8
    VDC_SET DCR, $0002
    VDC_SET CR, $008C           ; BB, VBlank and raster interrupts
    lda #$05
    sta IRQ_DISABLE
    cli

    ; ---- 4-6: a VRAM-VRAM transfer started after the raster interrupt ----
    jsr lib_vsync
    stz.b SEEN
    lda.b RASTERS
-   cmp.b RASTERS
    beq -                       ; now at display line ~120
    sei
    VDC_SET $10, $2100          ; SOUR
    VDC_SET $11, $2200          ; DESR
    VDC_SET $12, $00FF          ; LENR: 256 words, starts the transfer
    VDC_SET MARR, $22FF
    st0 #VWR
    lda.w VDC_LO
    cmp #$FF
    bne +
    lda.w VDC_HI
    cmp #$AB
+   php
    pla                         ; P: Z set when $22FF already holds $ABFF
    cli
    and #$02
    jsr lib_check               ; 4 passes when it does not yet
    jsr lib_vsync
    sei
    VDC_SET MARR, $22FF
    st0 #VWR
    lda.w VDC_LO
    cmp #$FF
    bne +
    lda.w VDC_HI
    cmp #$AB
+   php
    pla
    cli
    and #$02
    eor #$02
    jsr lib_check               ; 5
    lda.b SEEN
    and #$10
    eor #$10
    jsr lib_check               ; 6

    ; ---- 7: one raster interrupt per frame ----
    ldx #4
-   jsr lib_vsync
    lda.b FRAME_RR
    cmp #1
    bne +
    dex
    bne -
+   jsr lib_check
    jsr lib_finish
main:
    bra main

; Entry (row r, column c): character $180 + (c & 15), palette (r >> 1) & 15. Character n has
; 2-dot stripes of colours n..n+3 (mod 16): colour 0 is transparent, so characters 13-15 carry
; narrow black (backdrop) stripes and character 0 is an 8-dot black column, every 16 columns; in
; palette 0 (rows 0-1, 32-33) colour 1 is the text's white, so there those stripes are white. Row 0 carries
; "KIWI VDC BG" in palette 0 from column 2; rows 3 and 28 label the two parts of the screen.
fill_bat:
    lda #0
    tax
    jsr lib_mawr
    stz.b ZP_TMP                ; row
--  ldy #0                      ; column
-   tya
    and #$0F
    ora #$80
    sta.w VDC_LO
    lda.b ZP_TMP
    lsr a
    and #$0F
    asl a
    asl a
    asl a
    asl a
    ora #$01
    sta.w VDC_HI
    iny
    cpy #64
    bne -
    inc.b ZP_TMP
    lda.b ZP_TMP
    cmp #64
    bne --
    lda #2
    ldx #0
    jsr lib_mawr
    lda #<title
    sta.b ZP_PTR
    lda #>title
    sta.b ZP_PTR+1
    stz.b ZP_TMP
    jsr lib_print
    ; labels where they show: row 3 from column 52 (the top part, BXR 400 = column 50), row 28
    ; from column 2 (the bottom part, BYR 200 = row 25)
    lda #<(3 * 64 + 52)
    ldx #>(3 * 64 + 52)
    jsr lib_mawr
    lda #<label_top
    sta.b ZP_PTR
    lda #>label_top
    sta.b ZP_PTR+1
    jsr lib_print
    lda #<(28 * 64 + 2)
    ldx #>(28 * 64 + 2)
    jsr lib_mawr
    lda #<label_bottom
    sta.b ZP_PTR
    lda #>label_bottom
    sta.b ZP_PTR+1
    jmp lib_print

; 256 background colours: entry i = (i * 2) & $1FF; colour 1 of palette 0 white for the text;
; the border ($100) dark blue.
palettes:
    stz VCE_CTA_LO
    stz VCE_CTA_HI
    ldx #0
-   txa
    asl a
    sta VCE_CTW_LO
    lda #0
    rol a
    sta VCE_CTW_HI
    inx
    bne -
    lda #1
    sta VCE_CTA_LO
    stz VCE_CTA_HI
    lda #$FF
    sta VCE_CTW_LO
    lda #$01
    sta VCE_CTW_HI
    stz VCE_CTA_LO
    lda #$01
    sta VCE_CTA_HI
    lda #$03
    sta VCE_CTW_LO
    stz VCE_CTW_HI
    rts

; IRQ1: on VBlank count the frame and set the top scroll; on the raster interrupt the bottom.
irq1:
    pha
    lda.w VDC_AR
    tsb.b SEEN
    bit #$04
    beq +
    pha
    inc.b RASTERS
    inc.b RR_NOW
    VDC_SET BXR, 4
    VDC_SET BYR, 200
    pla
+   bit #$20
    beq +
    inc.b R_FRAMES
    bne ++
    inc.b R_FRAMES+1
++  lda.b RR_NOW
    sta.b FRAME_RR
    stz.b RR_NOW
    VDC_SET BXR, 400
    VDC_SET BYR, 8
+   pla
    rti

irq2:
timer:
nmi:
    stz IRQ_STATUS
    rti

title:
    .db "KIWI VDC BG", 0
label_top:
    .db "TOP BXR 400", 0
label_bottom:
    .db "RCR SPLIT: BXR 4 BYR 200", 0

.INCLUDE "../common/lib.s"
.INCLUDE "../common/font.inc"
.INCLUDE "../common/vdc-data.inc"

.ENDS

.ORG $1FF6
.SECTION "vectors" FORCE
    .dw irq2, irq1, timer, nmi, reset
.ENDS
