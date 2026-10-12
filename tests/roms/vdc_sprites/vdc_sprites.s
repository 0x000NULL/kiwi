; vdc_sprites.pce: the HuC6270's sprites against its manual (H7-19 to H7-24, H7-4). MIT.
;
; The screen (the golden): every size (16x16, 32x16, 16x32, 32x32, 16x64, 32x64) and flip;
; cells coloured by their number so the order of combined cells shows (scripts/make-vdc-data.py:
; cell n = colour n + 1, a colour-14 block top left, a colour-13 block top right); a sprite behind
; and one in front of background text (SPBG); two overlapping sprites (the lower SATB index in
; front); a row of 17 sprites on the same lines, of which the first 16 show; sprite 0 over
; sprite 1.
;
; Checks (R_FAILED = the first failing):
;   1  16 cells on a line: OR (overflow) never set          (H7-19: up to 16 per line)
;   2  sprite 0 alone: CR (collision) never set              (H7-4 (a))
;   3  DS set by the SATB auto-transfer with DCR bit 0       (H7-4 (d), H7-11)
;   4  17 sprites on a line: OR set                          (H7-4 (b), H7-19)
;   5  sprite 0 over sprite 1: CR set                        (H7-4 (a))

.INCLUDE "../common/kiwi.inc"

.DEFINE SEEN    $0E      ; the VDC status bits seen by the IRQ1 handler
.DEFINE SAT_RAM $2200    ; the sprite attribute table built in work RAM
.DEFINE SAT_VRAM $7F00

; A SAT entry: screen y, screen x, cell (0-7), attributes (H7-20/H7-21: Y + 64, X + 32,
; pattern code = VRAM address >> 5, the cells at VRAM $2000).
.MACRO SPR
    .dw (\1) + 64, (\2) + 32, ($2000 >> 5) + (\3) * 2, \4
.ENDM

.DEFINE CGX   $0100
.DEFINE CGY32 $1000
.DEFINE CGY64 $3000
.DEFINE XFLIP $0800
.DEFINE YFLIP $8000
.DEFINE SPBG  $0080

.BANK 0 SLOT 0
.ORG $0000

.SECTION "vdc_sprites" FORCE

reset:
    KIWI_START
    lda #1
    sta.b CHECK_NO
    jsr lib_vdc_256
    jsr lib_vce_5mhz
    jsr palettes
    jsr lib_font
    jsr lib_clear_bat
    ; the sprite cells at VRAM $2000 (TIA to the VDC's data port, low and high byte in turn)
    lda #$00
    ldx #$20
    jsr lib_mawr
    tia sprite_cells, VDC_LO, sprite_cells_end - sprite_cells
    ; text for the priority row: row 17 (y 136), columns 2-29
    lda #<(17 * 32 + 2)
    ldx #>(17 * 32 + 2)
    jsr lib_mawr
    lda #<prio_text
    sta.b ZP_PTR
    lda #>prio_text
    sta.b ZP_PTR+1
    stz.b ZP_TMP
    jsr lib_print

    ; phase A: the SAT without the 17th sprite, sprite 0 alone
    tii sat_table, SAT_RAM, 512
    jsr upload_sat
    VDC_SET DCR, $0011          ; SATB auto-transfer each VBlank, DS interrupt on
    VDC_SET $13, SAT_VRAM       ; DVSSR
    VDC_SET CR, $00CB           ; BB SB, VBlank, overflow and collision interrupts
    lda #$05
    sta IRQ_DISABLE
    cli
    jsr settle
    lda.b SEEN
    and #$02
    jsr lib_check               ; 1: no OR
    lda.b SEEN
    and #$01
    jsr lib_check               ; 2: no CR
    lda.b SEEN
    and #$08
    eor #$08
    jsr lib_check               ; 3: DS seen

    ; phase B: the 17th sprite on the line, sprite 0 over sprite 1
    ldx #0
-   lda sat_b.w,x
    sta SAT_RAM + 35 * 8,x
    lda sat_b0.w,x
    sta SAT_RAM,x
    inx
    cpx #8
    bne -
    jsr upload_sat
    jsr settle
    lda.b SEEN
    and #$02
    eor #$02
    jsr lib_check               ; 4: OR seen
    lda.b SEEN
    and #$01
    eor #$01
    jsr lib_check               ; 5: CR seen
    jsr lib_finish
main:
    bra main

; Two frames for the SAT to reach the SATB and show, then three frames of status.
settle:
    jsr lib_vsync
    jsr lib_vsync
    stz.b SEEN
    jsr lib_vsync
    jsr lib_vsync
    jsr lib_vsync
    rts

upload_sat:
    lda #<SAT_VRAM
    ldx #>SAT_VRAM
    jsr lib_mawr
    tia SAT_RAM, VDC_LO, 512
    rts

; Background palette 0: black, text white. Sprite palette 0: colours 1-12 a ramp, 13 yellow,
; 14 black, 15 white; palette 1 the same in reds.
palettes:
    stz VCE_CTA_LO
    stz VCE_CTA_HI
    lda #<$000
    sta VCE_CTW_LO
    lda #>$000
    sta VCE_CTW_HI
    lda #<$1FF
    sta VCE_CTW_LO
    lda #>$1FF
    sta VCE_CTW_HI
    stz VCE_CTA_LO
    lda #$01
    sta VCE_CTA_HI
    ldx #0
-   lda sprite_pal.w,x
    sta VCE_CTW_LO
    inx
    lda sprite_pal.w,x
    sta VCE_CTW_HI
    inx
    cpx #sprite_pal_end - sprite_pal
    bne -
    rts

irq1:
    pha
    lda.w VDC_AR
    tsb.b SEEN
    and #$20
    beq +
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

; GGGRRRBBB
sprite_pal:
    .dw $000, $007, $038, $03F, $1C0, $1C7, $1F8, $0C7, $118, $0D2, $092, $1D0, $0FF, $1F8, $000, $1FF
    .dw $000, $018, $030, $038, $058, $070, $078, $0B8, $0F8, $038, $030, $028, $020, $1F8, $000, $1FF
sprite_pal_end:

prio_text:
    .db "BEHIND  FRONT   ORDER", 0

sat_table:
    SPR 200, 220, 0, 0                  ; 0: alone in phase A
    SPR 16, 16, 0, 0                    ; 1: 16x16
    SPR 16, 40, 0, XFLIP                ; 2
    SPR 16, 64, 0, YFLIP                ; 3
    SPR 16, 88, 0, XFLIP | YFLIP        ; 4
    SPR 16, 120, 0, CGX                 ; 5: 32x16, cells 0 1
    SPR 16, 160, 0, CGX | XFLIP         ; 6
    SPR 16, 200, 0, CGX | 1             ; 7: palette 1
    SPR 48, 16, 0, CGY32                ; 8: 16x32, cells 0 2
    SPR 48, 40, 0, CGY32 | YFLIP        ; 9
    SPR 48, 64, 0, CGX | CGY32          ; 10: 32x32, cells 0 1 / 2 3
    SPR 48, 104, 0, CGX | CGY32 | XFLIP | YFLIP ; 11
    SPR 48, 144, 0, CGY64               ; 12: 16x64, cells 0 2 4 6
    SPR 48, 168, 0, CGX | CGY64         ; 13: 32x64, cells 0-7
    SPR 48, 208, 0, CGX | CGY64 | XFLIP ; 14
    SPR 132, 16, 2, 0                   ; 15: behind the text
    SPR 132, 80, 2, SPBG                ; 16: in front of the text
    SPR 132, 144, 4, SPBG               ; 17: in front of 18
    SPR 136, 152, 6, SPBG               ; 18
    SPR 176, 8, 1, 0                    ; 19-34: 16 on one line
    SPR 176, 23, 1, 0
    SPR 176, 38, 1, 0
    SPR 176, 53, 1, 0
    SPR 176, 68, 1, 0
    SPR 176, 83, 1, 0
    SPR 176, 98, 1, 0
    SPR 176, 113, 1, 0
    SPR 176, 128, 1, 0
    SPR 176, 143, 1, 0
    SPR 176, 158, 1, 0
    SPR 176, 173, 1, 0
    SPR 176, 188, 1, 0
    SPR 176, 203, 1, 0
    SPR 176, 218, 1, 0
    SPR 176, 233, 1, 0
    .REPT 29                            ; 35-63: off the display (Y = 0 is above it)
    .dw 0, 0, 0, 0
    .ENDR
sat_b:
    SPR 176, 240, 3, 0                  ; 35 in phase B: the 17th
sat_b0:
    SPR 20, 20, 7, 0                    ; 0 in phase B: over sprite 1

.INCLUDE "../common/lib.s"
.INCLUDE "../common/font.inc"
.INCLUDE "../common/vdc-data.inc"

.ENDS

.ORG $1FF6
.SECTION "vectors" FORCE
    .dw irq2, irq1, timer, nmi, reset
.ENDS
