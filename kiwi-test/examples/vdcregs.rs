//! The VDC's display registers and sprite limits after N frames of a card:
//!   cargo run --release -p kiwi-test --example vdcregs -- <card> <frames>
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let pce = kiwi_test::run(std::path::Path::new(&a[1]), a[2].parse()?)?;
    let v = &pce.bus.vdc;
    println!(
        "HSR {:04x} HDR {:04x} VPR {:04x} VDW {:04x} VCR {:04x} MWR {:04x} CR {:04x} VCE CR {:02x} limits {:?}",
        v.hsr,
        v.hdr,
        v.vpr,
        v.vdw,
        v.vcr,
        v.mwr,
        v.cr,
        pce.bus.vce.cr,
        v.sprite_limits()
    );
    Ok(())
}
