; timer.pce: the HuC6280's timer against Hudson's Hardware Manual (HB-14, HB-20 to HB-22). MIT.
;
; The timer counts down once per 1024 clocks of master / 3 (HB-20: "PPS3 is further divided by
; 1,024"), so once per 1024 CPU cycles at high speed and once per 256 at low speed (master / 12).
; Starting it (Start/Stop 0 -> 1) loads the counter from the reload register and resets the
; prescaler (HB-20, HB-21); a borrow out of 0 reloads it and sets TIQ, which a write to $1403
; clears (HB-14). With reload 3, TIQ comes 4 counts after the start: 4096 cycles fast, 1024 slow.
;
; The poll loop below takes 21 cycles a pass (INC zp 6, BNE taken 4, LDA abs 5, AND #nn 2, BEQ
; taken 4: SS-48, SS-27, SS-53, SS-18, SS-24), so it runs 4096 / 21 = 195 passes fast and
; 1024 / 21 = 48.8 slow, give or take the instructions around it.
;
; Checks (the result block's R_FAILED holds the first that fails; 8 checks):
;   1  the counter reads the reload value right after the start
;   2  TIQ after 193-197 polls at high speed
;   3  the counter has reloaded (3) at the borrow
;   4  a write to $1403 clears TIQ
;   5  TIQ after 47-50 polls at low speed
;   6  stopped, the counter holds over 1500 cycles
;   7  the timer interrupt goes through $FFFA (TIQD clear, I clear)
;   8  10 timer interrupts at reload 0 take 480-519 polls: 10 x 1024 cycles, less 10 handler
;      runs of 26 (the interrupt 8, STZ abs 5, INC zp 6, RTI 7), at 20 cycles a poll (INC zp 6,
;      BNE 4, LDA zp 4, CMP #nn 2, BCC 4): 499

.INCLUDE "../common/kiwi.inc"

.DEFINE CNT      $20     ; poll counter (16 bits)
.DEFINE TICKS    $22     ; timer interrupts taken
.DEFINE CHECK    $23     ; the check being run

.BANK 0 SLOT 0
.ORG $0000

.SECTION "timer" FORCE

reset:
    KIWI_START

    ; ---- 1: the counter loads from the reload register at the start ----
    lda #1
    sta.b CHECK
    lda #3
    sta TIMER_CNT
    lda #1
    sta TIMER_CTL
    lda TIMER_CNT
    and #$7F
    cmp #3
    jsr check_eq

    ; ---- 2: TIQ after 4096 cycles at high speed ----
    inc.b CHECK
    jsr restart
    jsr poll
    lda.b CNT+1
    bne fail2
    lda.b CNT
    cmp #193
    bcc fail2
    cmp #198
    bcs fail2
    jsr pass
    bra +
fail2:
    jsr fail
+
    ; ---- 3: reloaded at the borrow ----
    inc.b CHECK
    lda TIMER_CNT
    and #$7F
    cmp #3
    jsr check_eq

    ; ---- 4: writing $1403 clears TIQ ----
    inc.b CHECK
    stz IRQ_STATUS
    lda IRQ_STATUS
    and #$04
    cmp #0
    jsr check_eq

    ; ---- 5: TIQ after 1024 cycles at low speed ----
    inc.b CHECK
    csl
    jsr restart
    jsr poll
    csh
    lda.b CNT+1
    bne fail5
    lda.b CNT
    cmp #47
    bcc fail5
    cmp #51
    bcs fail5
    jsr pass
    bra +
fail5:
    jsr fail
+
    ; ---- 6: stopped, the counter holds ----
    inc.b CHECK
    stz TIMER_CTL
    lda TIMER_CNT
    and #$7F
    sta.b ZP_TMP
    ldx #0
-   nop
    nop
    dex
    bne -                   ; 256 x (2 + 2 + 2 + 4) = 2560 cycles
    lda TIMER_CNT
    and #$7F
    cmp.b ZP_TMP
    jsr check_eq

    ; ---- 7: the interrupt vectors through $FFFA ----
    inc.b CHECK
    stz.b TICKS
    lda #$03                ; IRQ2 and IRQ1 off, the timer's interrupt on
    sta IRQ_DISABLE
    jsr restart
    cli
-   lda.b TICKS
    beq -
    sei
    lda #$07
    sta IRQ_DISABLE
    lda.b TICKS
    cmp #1
    jsr check_eq

    ; ---- 8: ten interrupts at reload 0 ----
    inc.b CHECK
    stz TIMER_CNT
    stz.b TICKS
    stz.b CNT
    stz.b CNT+1
    lda #$03
    sta IRQ_DISABLE
    stz TIMER_CTL
    stz IRQ_STATUS
    lda #1
    sta TIMER_CTL
    cli
-   inc.b CNT
    bne +
    inc.b CNT+1
+   lda.b TICKS
    cmp #10
    bcc -
    sei
    stz TIMER_CTL
    lda #$07
    sta IRQ_DISABLE
    ; 480 <= CNT < 520
    sec
    lda.b CNT
    sbc #<480
    sta.b ZP_TMP
    lda.b CNT+1
    sbc #>480
    bne fail8
    lda.b ZP_TMP
    cmp #40
    bcs fail8
    jsr pass
    bra +
fail8:
    jsr fail
+
    ; ---- done ----
    lda.b R_FAILED
    bne +
    KIWI_DONE 1
    bra main
+   KIWI_DONE $FF
main:
    bra main

; Stops the timer, clears TIQ and the poll count, starts it with reload 3.
restart:
    stz TIMER_CTL
    lda #3
    sta TIMER_CNT
    stz IRQ_STATUS
    stz.b CNT
    stz.b CNT+1
    lda #1
    sta TIMER_CTL
    rts

; Counts passes (21 cycles each) until TIQ is set.
poll:
-   inc.b CNT
    bne +
    inc.b CNT+1
+   lda IRQ_STATUS
    and #$04
    beq -
    rts

check_eq:
    beq pass
fail:
    lda.b R_FAILED
    bne +
    lda.b CHECK
    sta.b R_FAILED
+   rts
pass:
    inc.b R_PASSED
    rts

timer_irq:
    stz IRQ_STATUS
    inc.b TICKS
    rti

irq1:
    pha
    lda.w VDC_AR
    pla
    rti

irq2:
nmi:
    rti

.ENDS

.ORG $1FF6
.SECTION "vectors" FORCE
    .dw irq2, irq1, timer_irq, nmi, reset
.ENDS
