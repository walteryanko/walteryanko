//! Bounded phrase-envelope correlation. No time stretch or phoneme alignment.
use super::*;
use analysis::Analysis;
#[derive(Clone, Debug, Serialize)]
pub struct Alignment {
    pub offset_ms: f64,
    pub confidence: f64,
    pub evidence: String,
}
pub fn align(lead: &Analysis, other: &Analysis, intensity: &str) -> Result<Alignment> {
    let amount = match intensity {
        "Natural" => 0.5,
        "Tight" => 0.8,
        "Very Tight" => 1.,
        _ => return Err("Intensidade inválida".into()),
    };
    let a = &lead.frames;
    let b = &other.frames;
    if a.len().min(b.len()) < 25 {
        return Err("Áudio muito curto para alinhar frases".into());
    }
    let feature = |f: &analysis::Frame| ((f.rms + 65.) / 45.).clamp(0., 1.);
    let mut scores = vec![];
    for lag in -20i32..=20 {
        let mut x = vec![];
        let mut y = vec![];
        for (i, f) in a.iter().enumerate() {
            let j = i as i32 + lag;
            if j >= 0 && (j as usize) < b.len() {
                x.push(feature(f));
                y.push(feature(&b[j as usize]));
            }
        }
        let n = x.len() as f64;
        let mx = x.iter().sum::<f64>() / n;
        let my = y.iter().sum::<f64>() / n;
        let mut cov = 0.;
        let mut xx = 0.;
        let mut yy = 0.;
        for (x, y) in x.iter().zip(y) {
            cov += (x - mx) * (y - my);
            xx += (x - mx).powi(2);
            yy += (y - my).powi(2)
        }
        let score = if xx * yy > 1e-9 {
            cov / (xx * yy).sqrt()
        } else {
            0.
        };
        scores.push((lag, score));
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (lag, score) = scores[0];
    if score < 0.55 {
        return Err(format!(
            "Alinhamento inseguro: correlação {:.2}. Use nudge manual.",
            score
        ));
    }
    Ok(Alignment{offset_ms:-(lag as f64)*20.*amount,confidence:score.clamp(0.,1.),evidence:format!("Correlação de envelope {:.2}; resolução 20 ms; deslocamento global com intensidade {:.0}%. Confira consoantes.",score,amount*100.)})
}
