//! Bounded background render for Master analysis and Full Auto diagnostics.
//! Same state selection, effect tail, latency and fail-safes as WAV render.
use crate::{
    analysis::StreamAnalysis,
    audio::Audio,
    dsp::Renderer,
    loudness::{LoudnessAnalyzer, LoudnessMetrics},
    master_export, Metrics, Project, Result,
};
use std::collections::BTreeMap;

/// PCM history is one 2048-frame block; decoded source buffers remain shared.
/// Consumers must not retain programme-length PCM.
pub struct RenderStream {
    renderer: Renderer,
    frames: usize,
}
impl RenderStream {
    pub fn new(p: &Project, audios: &BTreeMap<String, Audio>, mode: &str) -> Result<Self> {
        if audios.is_empty() {
            return Err("Importe áudio antes de analisar".into());
        }
        let mix = master_export::mix_for_mode(p, mode)?;
        let renderer = Renderer::new(audios, &mix, &p.automation, p.sample_rate)?;
        let tail = if mix.tracks.values().any(|t| t.send > 0.) {
            ((mix.reverb.decay + mix.reverb.predelay / 1000.) * p.sample_rate as f64) as usize
        } else {
            0
        };
        let frames = renderer
            .duration
            .checked_add(tail)
            .ok_or("Duração inválida")?;
        Ok(Self { renderer, frames })
    }
    pub fn frames(&self) -> usize {
        self.frames
    }
    pub fn run(
        mut self,
        cancel: &mut impl FnMut() -> bool,
        consume: &mut impl FnMut(&[[f32; 2]]) -> Result<()>,
    ) -> Result<()> {
        let mut block = [[0f32; 2]; 2048];
        for start in (0..self.frames).step_by(block.len()) {
            if cancel() {
                return Err(
                    "Análise cancelada; etapas concluídas e estado anterior preservados".into(),
                );
            }
            let count = (self.frames - start).min(block.len());
            for frame in &mut block[..count] {
                *frame = self.renderer.next_frame();
            }
            if self.renderer.fault || self.renderer.master_meters().fault {
                return Err("DSP não finito; análise bloqueada".into());
            }
            consume(&block[..count])?;
        }
        Ok(())
    }
}
pub fn measure(
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    mode: &str,
    cancel: &mut impl FnMut() -> bool,
) -> Result<(LoudnessMetrics, Metrics)> {
    measure_controlled(p, audios, mode, cancel, &mut |_, _| {})
}
pub fn measure_controlled(p: &Project, audios: &BTreeMap<String, Audio>, mode: &str, cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize, usize)) -> Result<(LoudnessMetrics, Metrics)> {
    let stream = RenderStream::new(p, audios, mode)?;
    let mut loudness = LoudnessAnalyzer::new(p.sample_rate, 2)?;
    let mut spectrum = StreamAnalysis::new(p.sample_rate, 2, stream.frames());
    let total = stream.frames();
    let mut processed = 0;
    let mut block = [0f32; 4096];
    stream.run(cancel, &mut |frames| {
        for (i, f) in frames.iter().enumerate() {
            block[2 * i] = f[0];
            block[2 * i + 1] = f[1];
            spectrum.push_frame([f[0] as f64, f[1] as f64]);
        }
        loudness.push_interleaved(&block[..frames.len() * 2])?;
        processed += frames.len();
        progress(processed, total);
        Ok(())
    })?;
    Ok((loudness.finish()?, spectrum.finish()))
}

/// Measure each candidate, then refine only trim/ceiling. No samples retained and
/// no live state is changed. A target outside the available gain/dynamics remains
/// an explicitly reported miss, never a fabricated successful measurement.
pub fn fit_loudness(
    p: &Project, audios: &BTreeMap<String, Audio>, plan: &crate::master_plan::MasterPlan,
    target: &crate::master_plan::MasterTarget, cancel: &mut impl FnMut() -> bool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<crate::master_plan::MasterPlan> {
    use crate::master_plan;
    master_plan::validate_target(target)?;
    let mut q=p.clone();
    q.mix.mastering=master_plan::validate_plan(&p.mix.mastering,plan,p.sample_rate)?;
    let mut best=None;
    let mut best_error=f64::INFINITY;
    let mut measured_lufs=None;
    for _ in 0..7 {
        let (m,_)=measure_controlled(&q,audios,"master",cancel,progress)?;
        let lufs=m.integrated_lufs.ok_or("Silêncio: não é possível ajustar loudness")?;
        let tp=m.true_peak_dbtp.ok_or("True peak indisponível")?;
        let difference=target.integrated_lufs-lufs;
        if m.clipped_samples==0 && tp<=target.true_peak_dbtp+0.05 && tp<=0. && difference.abs()<best_error {
            best_error=difference.abs();best=Some(q.mix.mastering.clone());measured_lufs=Some(lufs);
        }
        if best_error<=0.25 { break; }
        let state=&mut q.mix.mastering;
        if tp>target.true_peak_dbtp+0.05 {
            state.limiter.enabled=true;
            state.limiter.ceiling=(state.limiter.ceiling-(tp-target.true_peak_dbtp)-0.05).max(-12.);
        } else {
            let old=if state.input_trim.enabled {state.input_trim.gain}else{0.};
            let next=(old+difference.clamp(-6.,6.)).clamp(-24.,24.);
            if (next-old).abs()<0.001 {
                let next_drive=(state.limiter.input_gain+difference.clamp(-6.,6.)).clamp(0.,18.);
                if (next_drive-state.limiter.input_gain).abs()<0.001 { break; }
                state.limiter.enabled=true;state.limiter.input_gain=next_drive;
            } else {state.input_trim.enabled=true;state.input_trim.gain=next;}
        }
        crate::mastering::validate_state(state,p.sample_rate)?;
    }
    let best=best.ok_or("Proposta não respeitou a margem de pico medida; reduza o target/ceiling")?;
    let summary=format!("{} Alvo selecionado {:.1} LUFS / {:.1} dBTP; candidato medido {:.1} LUFS. {} Ajuste iterativo local, sem aplicar à mix.",plan.goal,target.integrated_lufs,target.true_peak_dbtp,measured_lufs.unwrap(),if best_error<=0.25 {"Loudness dentro de ±0.25 LU do alvo."} else {"Alvo não atingido dentro dos limites de ganho; não foi declarada equivalência."});
    let mut result=master_plan::state_plan(&p.mix.mastering,&best,&plan.goal,&summary,p.sample_rate)?;
    result.source=plan.source.clone();result.confidence=plan.confidence.clone();
    Ok(result)
}
