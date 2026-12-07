//! Decoder QA: local PCM dump for comparison with an independent decoder.
use std::{io::{BufWriter,Write},path::Path};
use stempilot_core::{audio,Result};
fn main()->Result<()> {
    let args:Vec<String>=std::env::args().skip(1).collect();
    if args.len()!=2{return Err("Usage: verify_mp3 INPUT.mp3 OUTPUT.f32".into());}
    let input=Path::new(&args[0]);
    let hash=audio::hash(input)?;
    let a=audio::decode(input,256*1024*1024)?;
    let file=std::fs::OpenOptions::new().write(true).create_new(true).open(&args[1]).map_err(|_|"Choose an unused output path")?;
    let mut writer=BufWriter::new(file);
    for &v in a.samples.iter(){writer.write_all(&v.to_le_bytes()).map_err(|_|"PCM write failed")?;}
    writer.flush().map_err(|_|"PCM flush failed")?;
    if hash!=audio::hash(input)?{return Err("Input changed during QA".into());}
    println!("{}",serde_json::json!({"sha256":hash,"sample_rate":a.sr,"channels":a.channels,"frames":a.frames(),"duration":a.duration(),"finite":a.samples.iter().all(|v|v.is_finite()),"original_unchanged":true}));
    Ok(())
}
