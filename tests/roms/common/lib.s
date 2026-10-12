; Kiwi's test ROMs: shared routines (MIT). Include inside the ROM's section, after kiwi.inc.
;
;   lib_vdc_256      the VDC for a 256 x 240 display (32 x 32 map, BG and sprites off)
;   lib_vce_5mhz     dot clock 5.37 MHz, 262 lines
;   lib_font         Kiwi's font into VRAM $1000 (tile $100 = ASCII $20), plane 0
;   lib_clear_bat    every entry of a 32 x 32 BAT to the space tile
;   lib_mawr         MAWR = X:A, then select VWR
;   lib_print        print the 0-terminated string at ZP_PTR in palette (ZP_TMP) at MAWR
;   lib_vsync        wait for the next VBlank (R_FRAMES changes)
;   lib_check        Z set: a pass (R_PASSED + 1), else a failure of check number CHECK_NO
;   lib_finish       status 1 if no check failed, else $FF; KIWI in the result block
;   lib_irq1_count   an IRQ1 handler that acknowledges the VDC and counts VBlanks

.DEFINE CHECK_NO $0F

lib_vdc_256:
    VDC_SET CR, $0000
    VDC_SET MWR, $0000
    VDC_SET HSR, $0202
    VDC_SET HDR, $041F
    VDC_SET VPR, $0F02
    VDC_SET VDW, $00EF
    VDC_SET VCR, $0003
    VDC_SET BXR, $0000
    VDC_SET BYR, $0000
    VDC_SET DCR, $0000
    VDC_SET RCR, $0000
    rts

lib_vce_5mhz:
    stz VCE_CR
    rts

lib_mawr:
    st0 #MAWR
    sta.w VDC_LO
    stx.w VDC_HI
    st0 #VWR
    rts

lib_clear_bat:
    lda #0
    tax
    jsr lib_mawr
    ldy #4
    ldx #0
-   stz.w VDC_LO
    lda #$01
    sta.w VDC_HI
    dex
    bne -
    dey
    bne -
    rts

lib_font:
    lda #$00
    ldx #$10
    jsr lib_mawr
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

; The string at ZP_PTR, palette in ZP_TMP (0-15), from MAWR on.
lib_print:
    ldy #0
-   lda (ZP_PTR),y
    beq +
    sec
    sbc #$20
    sta.w VDC_LO
    lda.b ZP_TMP
    asl a
    asl a
    asl a
    asl a
    ora #$01
    sta.w VDC_HI
    iny
    bra -
+   rts

lib_vsync:
    lda.b R_FRAMES
-   cmp.b R_FRAMES
    beq -
    rts

lib_check:
    beq +
    lda.b R_FAILED
    bne ++
    lda.b CHECK_NO
    sta.b R_FAILED
    bra ++
+   inc.b R_PASSED
++  inc.b CHECK_NO
    rts

lib_finish:
    lda.b R_FAILED
    bne +
    KIWI_DONE 1
    rts
+   KIWI_DONE $FF
    rts

lib_irq1_count:
    pha
    lda.w VDC_AR
    and #$20
    beq +
    inc.b R_FRAMES
    bne +
    inc.b R_FRAMES+1
+   pla
    rti
