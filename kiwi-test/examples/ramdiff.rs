//! Work-RAM bytes that move with a held direction: loads a state, runs `n` frames with nothing
//! held and again holding `button`, prints the bytes that differ (finds a game's player position).
//!
//!   cargo run --release -p kiwi-test --example ramdiff -- <card> <state> <button> <n>

fn run(card: &std::path::Path, state: &[u8], held: u16, n: u32) -> anyhow::Result<Vec<u8>> {
    let mut pce = kiwi_test::open(card)?;
    pce.load_state(state).map_err(|e| anyhow::anyhow!(e))?;
    for _ in 0..n {
        pce.set_buttons(held);
        pce.run_frame();
    }
    Ok(pce.ram().to_vec())
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let card = std::path::Path::new(&a[1]);
    let state = std::fs::read(&a[2])?;
    let b = kiwi_test::button_bit(&a[3]).ok_or_else(|| anyhow::anyhow!("button?"))?;
    let n: u32 = a[4].parse()?;
    let (x, y) = (run(card, &state, 0, n)?, run(card, &state, b, n)?);
    for i in 0..x.len() {
        if x[i] != y[i] {
            print!("{i:04x}:{:02x}>{:02x} ", x[i], y[i]);
        }
    }
    println!();
    Ok(())
}
