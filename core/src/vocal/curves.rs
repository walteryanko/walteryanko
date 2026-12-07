use serde::{de::Error, Deserialize, Deserializer, Serializer};
pub fn quantize(c: [f64; 5]) -> [f64; 5] {
    [
        (c[0] * 1000.).round() / 1000.,
        (c[1] * 100.).round() / 100.,
        (c[2] * 1000.).round() / 1000.,
        (c[3] * 255.).round() / 255.,
        (c[4] * 255.).round() / 255.,
    ]
}
pub fn serialize<S: Serializer>(v: &[[f64; 5]], s: S) -> Result<S::Ok, S::Error> {
    let mut out = String::from("v1:");
    const H: &[u8] = b"0123456789abcdef";
    for c in v {
        let mut b = [0u8; 10];
        b[..4].copy_from_slice(&((c[0] * 1000.).round() as u32).to_le_bytes());
        b[4..6].copy_from_slice(&((c[1] * 100.).round() as i16).to_le_bytes());
        b[6..8].copy_from_slice(&((c[2] * 1000.).round() as i16).to_le_bytes());
        b[8] = (c[3] * 255.).round() as u8;
        b[9] = (c[4] * 255.).round() as u8;
        for x in b {
            out.push(H[(x >> 4) as usize] as char);
            out.push(H[(x & 15) as usize] as char)
        }
    }
    s.serialize_str(&out)
}
pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<[f64; 5]>, D::Error> {
    let s = String::deserialize(d)?;
    let b = s
        .strip_prefix("v1:")
        .ok_or_else(|| D::Error::custom("Unknown curve format"))?
        .as_bytes();
    if b.len() % 20 != 0 || b.len() > 7200020 {
        return Err(D::Error::custom("Invalid curve size"));
    }
    let digit = |x: u8| match x {
        b'0'..=b'9' => Some(x - b'0'),
        b'a'..=b'f' => Some(x - b'a' + 10),
        _ => None,
    };
    let mut out = vec![];
    for row in b.chunks_exact(20) {
        let mut x = [0u8; 10];
        for i in 0..10 {
            x[i] = digit(row[2 * i])
                .zip(digit(row[2 * i + 1]))
                .map(|(a, b)| a * 16 + b)
                .ok_or_else(|| D::Error::custom("Invalid curve hex"))?
        }
        out.push([
            u32::from_le_bytes(x[..4].try_into().unwrap()) as f64 / 1000.,
            i16::from_le_bytes(x[4..6].try_into().unwrap()) as f64 / 100.,
            i16::from_le_bytes(x[6..8].try_into().unwrap()) as f64 / 1000.,
            x[8] as f64 / 255.,
            x[9] as f64 / 255.,
        ])
    }
    Ok(out)
}
