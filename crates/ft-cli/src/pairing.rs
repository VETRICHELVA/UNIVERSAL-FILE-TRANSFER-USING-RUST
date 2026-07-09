use qrcode::{render::unicode, QrCode};
use rand::Rng;

pub fn generate_session_code() -> String {
    const WORDS: &[&str] = &[
        "swift", "cedar", "amber", "quartz", "raven", "maple", "silver", "harbor", "signal",
        "meadow", "copper", "summit", "lunar", "ember", "willow", "north",
    ];
    let mut rng = rand::thread_rng();
    let w1 = WORDS[rng.gen_range(0..WORDS.len())];
    let w2 = WORDS[rng.gen_range(0..WORDS.len())];
    let num: u16 = rng.gen_range(1000..=9999);
    format!("{w1}-{w2}-{num}")
}

pub fn render_qr_terminal(payload: &str) -> anyhow::Result<String> {
    let code = QrCode::new(payload)?;
    Ok(code.render::<unicode::Dense1x2>().quiet_zone(true).build())
}
