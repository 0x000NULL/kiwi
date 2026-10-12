; Kiwi's test ROMs: shared definitions (MIT). WLA-DX v10.7, wla-huc6280.
;
; Every ROM is one 8 KB bank at logical $E000 (MPR7 = 0 at reset) with its vectors at $FFF6.
; The ROM sets MPR0 = $FF (I/O at $0000) and MPR1 = $F8 (work RAM at $2000).
;
; The result block, read by kiwi-test from the start of work RAM (zero page $00-$0F):
;   $00-$03  "KIWI" once the ROM's checks have run and it is in its main loop
;   $04      status: 0 running, 1 passed, $FF failed
;   $05      the number of the first failed check (0 when none)
;   $06-$07  frames counted by the VBlank interrupt (little endian)
;   $08      checks passed

.MEMORYMAP
    DEFAULTSLOT 0
    SLOT 0 START $E000 SIZE $2000
.ENDME

.ROMBANKMAP
    BANKSTOTAL 1
    BANKSIZE $2000
    BANKS 1
.ENDRO

; ---- I/O (MPR0 = $FF) ----------------------------------------------------------------------
; The VDC's ports are below $100: write their accesses as `sta.w VDC_LO` and so on, or WLA-DX
; assembles a zero-page access (which the HuC6280 sends to $2000-$20FF).
.DEFINE VDC_AR      $0000   ; write: register select; read: status
.DEFINE VDC_LO      $0002
.DEFINE VDC_HI      $0003
.DEFINE VCE_CR      $0400
.DEFINE VCE_CTA_LO  $0402
.DEFINE VCE_CTA_HI  $0403
.DEFINE VCE_CTW_LO  $0404
.DEFINE VCE_CTW_HI  $0405
.DEFINE TIMER_CNT   $0C00
.DEFINE TIMER_CTL   $0C01
.DEFINE PAD         $1000
.DEFINE IRQ_DISABLE $1402
.DEFINE IRQ_STATUS  $1403

; VDC registers
.DEFINE MAWR $00
.DEFINE MARR $01
.DEFINE VWR  $02
.DEFINE CR   $05
.DEFINE RCR  $06
.DEFINE BXR  $07
.DEFINE BYR  $08
.DEFINE MWR  $09
.DEFINE HSR  $0A
.DEFINE HDR  $0B
.DEFINE VPR  $0C
.DEFINE VDW  $0D
.DEFINE VCR  $0E
.DEFINE DCR  $0F

; ---- the result block (zero page) ----------------------------------------------------------
.DEFINE R_SIG     $00
.DEFINE R_STATUS  $04
.DEFINE R_FAILED  $05
.DEFINE R_FRAMES  $06
.DEFINE R_PASSED  $08
; scratch for the ROMs
.DEFINE ZP_PTR    $10
.DEFINE ZP_TMP    $12

; Sets VDC register \1 to the 16-bit value \2.
.MACRO VDC_SET
    st0 #\1
    st1 #<(\2)
    st2 #>(\2)
.ENDM

; The common start: interrupts off, high speed, the stack, MPR0/MPR1, work RAM cleared.
.MACRO KIWI_START
    sei
    csh
    cld
    ldx #$FF
    txs
    lda #$FF
    tam #$01
    lda #$F8
    tam #$02
    stz $2000
    tii $2000, $2001, $1FFF
    lda #$07
    sta IRQ_DISABLE
    stz TIMER_CTL
    stz IRQ_STATUS
.ENDM

; Marks the ROM as in its main loop with status \1.
.MACRO KIWI_DONE
    lda #'K'
    sta.b R_SIG
    lda #'I'
    sta.b R_SIG+1
    lda #'W'
    sta.b R_SIG+2
    lda #'I'
    sta.b R_SIG+3
    lda #\1
    sta.b R_STATUS
.ENDM
