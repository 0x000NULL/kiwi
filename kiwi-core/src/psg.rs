//! The HuC6280's programmable sound generator, from Hudson's PSG manual (PB-1 to PB-12): six
//! channels of 32 x 5-bit waveform memory, noise on channels 5 and 6, the LFO (channel 2
//! modulating channel 1's frequency), direct D/A (DDA), and the logarithmic amplitude levels.
//!
//! Timing: the PSG is driven by fmaster = 7.16 MHz, and a channel's output frequency is
//! fmaster / (2 x 32 x F) (PB-9), so its waveform address steps every F ticks of fmaster / 2 =
//! master / 6. The bus catches the PSG up to its own clock ([`Psg::sync`]) before every register
//! write and at the end of a frame. Output is stereo at [`SAMPLE_RATE`]: each sample is the exact
//! box average of every channel's (piecewise-constant) output over the sample's span, so high
//! notes do not alias.
//!
//! Amplitude (PB-10): R1 (LMAL/RMAL) and R5 (LAL/RAL) attenuate 3 dB a step from $F, AL (R4)
//! 1.5 dB a step from $1F; a channel is silent when any of them is 0 or when the 3 dB steps
//! (F - MAL) + (F - LAL) + (F - AL>>1) reach F (45 dB). The DAC's 0-31 output is centred (- 16).
//!
//! Not in the manual: the noise generator's shift register. Kiwi uses a 15-bit maximal-length
//! LFSR (x^15 + x^14 + 1) clocked at the manual's noise clock, fmaster / (2 x 32 x 2 x NF)
//! (PB-9), NF the complement of R7's five bits (NF = 0, "undefined", is taken as 32). COMPAT
//! "PSG" marks it unverified.

#[cfg(feature = "savestate")]
use serde::{Deserialize, Serialize};

/// The output rate.
pub const SAMPLE_RATE: u32 = 44_100;
/// PSG ticks per second: master / 6 (fmaster / 2 of the manual).
pub const PSG_HZ: u64 = 21_477_270 / 6;

/// Gain for an attenuation of `n` x 1.5 dB, n = 0..=95.
fn gain(n: u32) -> f32 {
    10f32.powf(-1.5 * n as f32 / 20.0)
}

#[derive(Clone, Default)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Channel {
    /// R2/R3: the 12-bit frequency divider F.
    pub freq: u16,
    /// R4 bit 7: sound on (and the waveform locked).
    pub on: bool,
    /// R4 bit 6: direct D/A.
    pub dda: bool,
    /// R4 bits 0-4.
    pub al: u8,
    /// R5: LAL (high nibble), RAL (low nibble).
    pub bal: u8,
    pub wave: [u8; 32],
    /// The waveform address: where the next R6 write goes (write mode) or the sample playing.
    pub pos: u8,
    /// The DDA value last written.
    pub dda_val: u8,
    /// Ticks left until the waveform address steps.
    counter: u32,
    /// R7 (channels 5, 6): noise on, noise frequency.
    pub noise: bool,
    pub noise_freq: u8,
    lfsr: u16,
    noise_counter: u32,
}

impl Channel {
    /// The 5-bit value this channel outputs now (before amplitude), or None when silent.
    fn level(&self, noise_ok: bool) -> Option<u8> {
        if !self.on {
            return None;
        }
        Some(if self.dda {
            self.dda_val
        } else if noise_ok && self.noise {
            if self.lfsr & 1 != 0 { 0x1F } else { 0 }
        } else {
            self.wave[self.pos as usize]
        })
    }

    fn noise_period(&self) -> u32 {
        let nf = (!self.noise_freq & 0x1F) as u32;
        64 * if nf == 0 { 32 } else { nf }
    }

    fn step_noise(&mut self) {
        let bit = ((self.lfsr >> 14) ^ (self.lfsr >> 13)) & 1;
        self.lfsr = ((self.lfsr << 1) | bit) & 0x7FFF;
    }
}

#[derive(Clone)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Psg {
    /// R0: the channel R2-R7 address.
    pub sel: u8,
    /// R1: LMAL (high nibble), RMAL (low nibble).
    pub mal: u8,
    /// R8: the LFO frequency.
    pub lfo_freq: u8,
    /// R9: LF TRG (bit 7), LF CTL (bits 0-1).
    pub lfo_ctl: u8,
    pub ch: [Channel; 6],
    /// PSG ticks run so far.
    ticks: u64,
    /// Output samples made so far (the next one ends at tick `sample_end(samples + 1)`).
    samples: u64,
    /// Area (value x ticks, centred) of each channel since the last sample.
    #[cfg_attr(feature = "savestate", serde(skip))]
    area: [i64; 6],
    /// Samples made since the frontend last drained them.
    #[cfg_attr(feature = "savestate", serde(skip))]
    pub out: Vec<[i16; 2]>,
}

impl Default for Psg {
    fn default() -> Psg {
        let mut ch: [Channel; 6] = Default::default();
        for c in &mut ch {
            c.lfsr = 1;
            c.counter = 0x1000;
        }
        Psg { sel: 0, mal: 0, lfo_freq: 0, lfo_ctl: 0, ch, ticks: 0, samples: 0, area: [0; 6], out: Vec::new() }
    }
}

/// The tick at which sample `n` ends.
fn sample_end(n: u64) -> u64 {
    n * PSG_HZ / SAMPLE_RATE as u64
}

impl Psg {
    pub fn write(&mut self, port: u32, v: u8) {
        let sel = (self.sel & 7) as usize;
        match port & 0x0F {
            0 => self.sel = v & 7,
            1 => self.mal = v,
            r @ 2..=7 if sel < 6 => {
                let c = &mut self.ch[sel];
                match r {
                    2 => c.freq = (c.freq & 0xF00) | v as u16,
                    3 => c.freq = (c.freq & 0x0FF) | ((v as u16 & 0x0F) << 8),
                    4 => {
                        let was_dda = c.dda;
                        c.on = v & 0x80 != 0;
                        c.dda = v & 0x40 != 0;
                        c.al = v & 0x1F;
                        // DDA set (on or off): the waveform address counter resets (PB-4); DDA
                        // going from 1 to 0 resets it too (pcetech.txt 10.)
                        if c.dda || was_dda {
                            c.pos = 0;
                        }
                    }
                    5 => c.bal = v,
                    6 => {
                        let d = v & 0x1F;
                        if c.dda {
                            c.dda_val = d;
                        } else if !c.on {
                            c.wave[c.pos as usize] = d;
                            c.pos = (c.pos + 1) & 31;
                        }
                    }
                    _ => {
                        if sel >= 4 {
                            c.noise = v & 0x80 != 0;
                            c.noise_freq = v & 0x1F;
                        }
                    }
                }
            }
            8 => self.lfo_freq = v,
            9 => {
                self.lfo_ctl = v;
                // LF TRG: the LFO resets, channel 2's wave counter to 0 (PB-6)
                if v & 0x80 != 0 {
                    self.ch[1].pos = 0;
                    self.ch[1].counter = self.period(1);
                }
            }
            _ => {}
        }
    }

    fn lfo_on(&self) -> bool {
        self.lfo_ctl & 3 != 0
    }

    /// Ticks between waveform steps of channel `i`: F (0 taken as $1000); channel 2 under the LFO
    /// steps every F2 x FLF (PB-9); channel 1 under the LFO uses F plus channel 2's current value
    /// (-16..+15) shifted by 0, 2 or 4 (PB-7, PB-8).
    fn period(&self, i: usize) -> u32 {
        let f = |c: &Channel| if c.freq == 0 { 0x1000 } else { c.freq as u32 };
        if self.lfo_on() && i == 1 {
            let flf = if self.lfo_freq == 0 { 256 } else { self.lfo_freq as u32 };
            return f(&self.ch[1]) * flf;
        }
        if self.lfo_on() && i == 0 {
            let m = self.ch[1].wave[self.ch[1].pos as usize] as i32 - 16;
            let shift = [0, 0, 2, 4][(self.lfo_ctl & 3) as usize];
            return (f(&self.ch[0]) as i32 + (m << shift)).clamp(1, 0xFFFF) as u32;
        }
        f(&self.ch[i])
    }

    /// Runs `n` ticks, adding each channel's centred output area.
    fn run(&mut self, mut n: u64) {
        while n > 0 {
            // the next event: a waveform or noise step of some channel, or the end
            let mut step = n;
            for (i, c) in self.ch.iter().enumerate() {
                if c.on && !c.dda {
                    step = step.min(c.counter.max(1) as u64);
                    if i >= 4 && c.noise {
                        step = step.min(c.noise_counter.max(1) as u64);
                    }
                }
            }
            for (i, c) in self.ch.iter().enumerate() {
                if let Some(v) = c.level(i >= 4) {
                    self.area[i] += (v as i64 - 16) * step as i64;
                }
            }
            let trg = self.lfo_ctl & 0x80 != 0;
            for i in 0..6 {
                let (on, dda) = (self.ch[i].on, self.ch[i].dda);
                if !on || dda {
                    continue;
                }
                let c = &mut self.ch[i];
                c.counter = c.counter.max(1) - step as u32;
                if c.counter == 0 {
                    // LF TRG holds channel 2 at address 0
                    if !(i == 1 && trg && self.lfo_ctl & 3 != 0) {
                        c.pos = (c.pos + 1) & 31;
                    }
                    let p = self.period(i);
                    self.ch[i].counter = p;
                }
                let c = &mut self.ch[i];
                if i >= 4 && c.noise {
                    c.noise_counter = c.noise_counter.max(1) - step as u32;
                    if c.noise_counter == 0 {
                        c.step_noise();
                        c.noise_counter = c.noise_period();
                    }
                }
            }
            self.ticks += step;
            n -= step;
        }
    }

    /// Makes the sample ending at tick `sample_end(samples + 1)` from the areas.
    fn emit(&mut self, span: u64) {
        let (lmal, rmal) = ((self.mal >> 4) as u32, (self.mal & 15) as u32);
        let (mut l, mut r) = (0f32, 0f32);
        let mut gains = [(0f32, 0f32); 6];
        for (i, c) in self.ch.iter().enumerate() {
            let (lal, ral) = ((c.bal >> 4) as u32, (c.bal & 15) as u32);
            let al = c.al as u32;
            let side = |mal: u32, bal: u32| -> f32 {
                if mal == 0 || bal == 0 || al == 0 || (15 - mal) + (15 - bal) + (15 - (al >> 1)) >= 15 {
                    0.0
                } else {
                    gain(2 * (15 - mal) + 2 * (15 - bal) + (31 - al))
                }
            };
            gains[i] = (side(lmal, lal), side(rmal, ral));
        }
        for (i, &(gl, gr)) in gains.iter().enumerate() {
            let a = self.area[i] as f32 / span as f32;
            l += a * gl;
            r += a * gr;
            self.area[i] = 0;
        }
        // six channels at full scale (+-16) stay inside an i16
        const SCALE: f32 = 32767.0 / (6.0 * 16.0);
        self.out.push([(l * SCALE).round() as i16, (r * SCALE).round() as i16]);
    }

    /// Runs the PSG up to `master` (master clocks since power-on), making the samples that end by
    /// then.
    pub fn sync(&mut self, master: u64) {
        let target = master / 6;
        while self.ticks < target {
            let end = sample_end(self.samples + 1);
            let until = end.min(target);
            if until > self.ticks {
                self.run(until - self.ticks);
            }
            if self.ticks == end {
                let span = end - sample_end(self.samples);
                self.emit(span.max(1));
                self.samples += 1;
            }
        }
    }

    /// Output samples made since power-on.
    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// Moves the samples made so far into `out`.
    pub fn drain(&mut self, out: &mut Vec<[i16; 2]>) {
        out.append(&mut self.out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Channel `c` set up the manual's way (PB-5 (2)): select, reset the address, 32 wave words,
    /// frequency, full levels, sound on.
    fn play(p: &mut Psg, c: u8, wave: &[u8; 32], f: u16) {
        p.write(0, c);
        p.write(4, 0x40);
        p.write(4, 0x00);
        for &w in wave {
            p.write(6, w);
        }
        p.write(2, f as u8);
        p.write(3, (f >> 8) as u8);
        p.write(5, 0xFF);
        p.write(4, 0x9F);
    }

    fn square() -> [u8; 32] {
        std::array::from_fn(|i| if i < 16 { 31 } else { 0 })
    }

    fn master_for(samples: u64) -> u64 {
        sample_end(samples) * 6
    }

    #[test]
    fn a_square_wave_has_the_manuals_frequency() {
        // A4: F = 254 gives 440.45 Hz (PB-12)
        let mut p = Psg::default();
        p.write(1, 0xFF);
        play(&mut p, 0, &square(), 254);
        p.sync(master_for(SAMPLE_RATE as u64));
        let mut out = Vec::new();
        p.drain(&mut out);
        assert_eq!(out.len(), SAMPLE_RATE as usize);
        let rising = out.windows(2).filter(|w| w[0][0] <= 0 && w[1][0] > 0).count();
        assert!((439..=441).contains(&rising), "{rising} cycles in a second");
        assert!(out.iter().all(|s| s[0] == s[1]), "centred: left = right at full balance");
        let peak = out.iter().map(|s| s[0].abs()).max().unwrap();
        assert!(peak > 5000, "{peak}");
    }

    #[test]
    fn writes_fill_the_waveform_only_while_off() {
        let mut p = Psg::default();
        p.write(0, 2);
        p.write(4, 0x40); // reset the address
        p.write(4, 0x00);
        p.write(6, 7);
        p.write(6, 9);
        assert_eq!(&p.ch[2].wave[..3], &[7, 9, 0]);
        p.write(4, 0x80);
        p.write(6, 21);
        assert_eq!(p.ch[2].wave[2], 0, "on: the waveform is locked");
        p.write(4, 0xC0);
        p.write(6, 21);
        assert_eq!((p.ch[2].dda_val, p.ch[2].wave[0]), (21, 7), "DDA: straight to the DAC");
    }

    #[test]
    fn levels_follow_the_manuals_example() {
        // PB-10: LMAL C, RMAL 8, AL $1C or $1D (AL' E), LAL F, RAL 8: left 12 dB down, right silent
        let mut p = Psg::default();
        p.write(1, 0xC8);
        let dc = [31u8; 32];
        play(&mut p, 0, &dc, 100);
        p.write(4, 0x9D);
        p.write(5, 0xF8);
        p.sync(master_for(100));
        let mut out = Vec::new();
        p.drain(&mut out);
        let s = out[50];
        assert_eq!(s[1], 0, "45 dB: no sound");
        let full = 15.0 * 32767.0 / 96.0;
        let want = full * gain(2 * 3 + 2) as f64 as f32; // 3 x 3 dB + 1.5 dB (AL $1D)
        assert!((s[0] as f32 - want).abs() <= 1.0, "{} vs {want}", s[0]);
    }

    #[test]
    fn dda_plays_the_written_value() {
        let mut p = Psg::default();
        p.write(1, 0xFF);
        p.write(0, 3);
        p.write(5, 0xFF);
        p.write(4, 0xDF);
        p.write(6, 0x1F);
        p.sync(master_for(10));
        p.write(6, 0x00);
        p.sync(master_for(20));
        let mut out = Vec::new();
        p.drain(&mut out);
        assert!(out[5][0] > 0 && out[15][0] < 0, "{:?} {:?}", out[5], out[15]);
    }

    #[test]
    fn waveform_writes_and_the_address_reset() {
        // pcetech.txt 10.: the waveform takes data only with the channel off and DDA clear, and its
        // address resets when DDA goes from 1 to 0 (PB-4: also whenever DDA is written as 1).
        let mut p = Psg::default();
        p.write(0, 0);
        p.write(4, 0x00);
        p.write(6, 1);
        p.write(6, 2);
        assert_eq!((p.ch[0].wave[0], p.ch[0].wave[1], p.ch[0].pos), (1, 2, 2));
        p.write(4, 0x80); // on: writes are ignored
        p.write(6, 9);
        assert_eq!((p.ch[0].wave[2], p.ch[0].pos), (0, 2));
        p.write(4, 0x00);
        p.write(6, 3);
        assert_eq!(p.ch[0].pos, 3);
        p.write(4, 0x40); // DDA: the address resets, data goes to the DAC
        p.write(4, 0x00); // DDA 1 -> 0: resets again
        assert_eq!(p.ch[0].pos, 0);
        p.write(6, 7);
        assert_eq!(p.ch[0].wave[0], 7);
    }

    #[test]
    fn noise_is_noisy_and_off_channels_are_silent() {
        let mut p = Psg::default();
        p.write(1, 0xFF);
        p.write(0, 4);
        p.write(5, 0xFF);
        p.write(4, 0x9F);
        p.write(7, 0x9F); // noise, the fastest clock
        p.sync(master_for(2000));
        let mut out = Vec::new();
        p.drain(&mut out);
        let distinct: std::collections::HashSet<i16> = out.iter().map(|s| s[0]).collect();
        assert!(distinct.len() > 3, "noise varies");
        let mut q = Psg::default();
        q.write(1, 0xFF);
        q.sync(master_for(100));
        let mut out = Vec::new();
        q.drain(&mut out);
        assert!(out.iter().all(|s| *s == [0, 0]));
    }

    #[test]
    fn the_lfo_bends_channel_1() {
        let mut p = Psg::default();
        p.write(1, 0xFF);
        play(&mut p, 0, &square(), 254);
        let saw: [u8; 32] = std::array::from_fn(|i| i as u8);
        play(&mut p, 1, &saw, 10);
        p.write(8, 50);
        p.write(9, 0x01);
        // channel 1's period follows channel 2's value: F + (v - 16)
        p.ch[1].pos = 31;
        assert_eq!(p.period(0), 254 + 15);
        p.ch[1].pos = 0;
        assert_eq!(p.period(0), 254 - 16);
        p.write(9, 0x03);
        assert_eq!(p.period(0), 1, "254 - 256: held at 1");
        assert_eq!(p.period(1), 10 * 50, "channel 2 steps at the LFO rate");
    }

    #[test]
    fn sample_count_follows_the_clock() {
        let mut p = Psg::default();
        let frame = 1365 * 262;
        for f in 1..=60u64 {
            p.sync(f * frame);
        }
        let want = 60.0 * frame as f64 / 6.0 * SAMPLE_RATE as f64 / PSG_HZ as f64;
        assert!((p.out.len() as f64 - want).abs() <= 1.0, "{} vs {want}", p.out.len());
    }
}
