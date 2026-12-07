//! Bounded ordered overlap/add. A completed out-of-order segment never advances time.
use crate::SEGMENT;
use stempilot_core::Result;
pub(crate) struct Merge {
    pending: Vec<f64>,
    weights: Vec<f64>,
    stride: usize,
}
impl Merge {
    pub fn new(stride: usize) -> Result<Self> {
        if stride == 0 || stride > SEGMENT {
            return Err("Stride inválido".into());
        }
        Ok(Self {
            pending: vec![0.; SEGMENT * 8],
            weights: vec![0.; SEGMENT],
            stride,
        })
    }
    pub fn add(&mut self, target: &[f32], n: usize, mean: f64, scale: f64) -> Result<()> {
        if n == 0
            || n > SEGMENT
            || target.len() != n * 8
            || !mean.is_finite()
            || !scale.is_finite()
            || scale <= 0.
        {
            return Err("Segmento inválido".into());
        }
        for i in 0..n {
            let weight = (i + 1).min(SEGMENT - i) as f64 / (SEGMENT / 2) as f64;
            self.weights[i] += weight;
            for s in 0..4 {
                for c in 0..2 {
                    let value = target[s * n * 2 + i * 2 + c] as f64;
                    if !value.is_finite() {
                        return Err("Inferência não finita".into());
                    }
                    self.pending[i * 8 + s * 2 + c] += (value * scale + mean) * weight;
                }
            }
        }
        Ok(())
    }
    pub fn emit(
        &mut self,
        remaining: usize,
        mut write: impl FnMut(usize, f32) -> Result<()>,
    ) -> Result<usize> {
        let n = self.stride.min(remaining);
        for s in 0..4 {
            for i in 0..n {
                for c in 0..2 {
                    let sample = (self.pending[i * 8 + s * 2 + c] / self.weights[i]) as f32;
                    if !sample.is_finite() || sample.abs() > 16. {
                        return Err("Saída de separação fora do limite seguro".into());
                    }
                    write(s, sample)?;
                }
            }
        }
        self.pending.copy_within(n * 8.., 0);
        let end = self.pending.len() - n * 8;
        self.pending[end..].fill(0.);
        self.weights.copy_within(n.., 0);
        self.weights[SEGMENT - n..].fill(0.);
        Ok(n)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlap_preserves_alignment_and_length_at_all_modes() {
        for percent in [10, 15, 25] {
            let stride = SEGMENT * (100 - percent) / 100;
            let frames = SEGMENT + 2137;
            let mut merge = Merge::new(stride).unwrap();
            let mut out = [0usize; 4];
            for offset in (0..frames).step_by(stride) {
                let n = SEGMENT.min(frames - offset);
                let mut target = vec![0.; n * 8];
                for s in 0..4 {
                    for i in 0..n {
                        for c in 0..2 {
                            target[s * n * 2 + i * 2 + c] = ((offset + i) % 997) as f32 / 997.;
                        }
                    }
                }
                merge.add(&target, n, 0., 1.).unwrap();
                merge
                    .emit(frames - offset, |s, x| {
                        let frame = out[s] / 2;
                        assert!((x - (frame % 997) as f32 / 997.).abs() < 1e-6);
                        out[s] += 1;
                        Ok(())
                    })
                    .unwrap();
            }
            assert_eq!(out, [frames * 2; 4]);
        }
    }
    #[test]
    fn invalid_segments_cannot_be_merged() {
        let mut m = Merge::new(SEGMENT * 3 / 4).unwrap();
        assert!(m.add(&[f32::NAN; 8], 1, 0., 1.).is_err());
        assert!(m.add(&[0.; 7], 1, 0., 1.).is_err());
        assert!(Merge::new(0).is_err());
    }
}
