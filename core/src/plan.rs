use crate::{analysis::masking, model::*, Result};
fn range(x: f64, min: f64, max: f64) -> Result<()> {
    if !x.is_finite() || x < min || x > max {
        Err(format!("Valor inválido: esperado {min} a {max}"))
    } else {
        Ok(())
    }
}
fn update(v: &mut f64, a: &Action, min: f64, max: f64) -> Result<()> {
    let x = match a.operation.as_str() {
        "set" => a.value,
        "delta" => *v + a.value,
        _ => return Err("Operação desconhecida".into()),
    };
    range(x, min, max)?;
    *v = x;
    Ok(())
}
fn toggle(v: &mut bool, a: &Action) -> Result<()> {
    if a.operation != "set" || (a.value != 0.0 && a.value != 1.0) {
        return Err("Booleano inválido".into());
    }
    *v = a.value == 1.0;
    Ok(())
}
pub fn action(track: &str, processor: &str, parameter: &str, value: f64, reason: &str) -> Action {
    Action {
        track_id: track.into(),
        processor: processor.into(),
        parameter: parameter.into(),
        operation: "set".into(),
        value,
        reason: reason.into(),
        start: None,
        end: None,
        source_track: None,
    }
}
pub fn delta(track: &str, processor: &str, parameter: &str, value: f64, reason: &str) -> Action {
    let mut a = action(track, processor, parameter, value, reason);
    a.operation = "delta".into();
    a
}
fn apply_action(mix: &mut Mix, a: &Action, sr: u32) -> Result<()> {
    if !a.value.is_finite() || a.reason.len() > 2000 {
        return Err("Ação inválida".into());
    }
    if a.source_track.is_some() && !(a.processor == "sidechain" && a.parameter == "source") {
        return Err("source_track só é permitido em sidechain/source".into());
    }
    if a.track_id == "master" {
        return match (a.processor.as_str(), a.parameter.as_str()) {
            ("master", "gain") => update(&mut mix.master, a, -60.0, 12.0),
            ("reverb", "decay") => update(&mut mix.reverb.decay, a, 0.2, 6.0),
            ("reverb", "predelay") => update(&mut mix.reverb.predelay, a, 0.0, 250.0),
            ("reverb", "damping") => update(&mut mix.reverb.damping, a, 0.0, 0.95),
            ("reverb", "wet") => update(&mut mix.reverb.wet, a, 0.0, 1.0),
            _ => Err("Processor ou parâmetro de master desconhecido".into()),
        };
    }
    if BUS_IDS.contains(&a.track_id.as_str()) {
        let bus = mix.buses.get_mut(&a.track_id).ok_or("Bus inexistente")?;
        return match (a.processor.as_str(), a.parameter.as_str()) {
            ("bus", "gain") => update(&mut bus.gain, a, -60.0, 12.0),
            ("bus", "mute") => toggle(&mut bus.mute, a),
            _ => Err("Processor ou parâmetro de bus desconhecido".into()),
        };
    }
    if a.processor == "macro" {
        if a.operation != "set" || !crate::macros::MACRO_NAMES.contains(&a.parameter.as_str()) {
            return Err("Macro ou operação desconhecida".into());
        }
        if !mix.tracks.contains_key(&a.track_id) {
            return Err("Track inexistente para macro".into());
        }
        range(a.value, 0.0, 1.0)?;
        mix.macro_bases
            .entry(a.track_id.clone())
            .or_insert_with(|| mix.tracks[&a.track_id].clone());
        mix.macro_values
            .entry(a.track_id.clone())
            .or_default()
            .insert(a.parameter.clone(), a.value);
        return Ok(());
    }
    if a.processor == "sidechain" && a.parameter == "source" {
        if a.operation != "set" || a.value != 0.0 {
            return Err("Atribuição de sidechain inválida".into());
        }
        if let Some(s) = &a.source_track {
            if !mix.tracks.contains_key(s) || s == &a.track_id {
                return Err("Origem do sidechain inexistente ou circular".into());
            }
        }
        let p = mix.tracks.get_mut(&a.track_id).ok_or("Track inexistente")?;
        p.sidechain.source = a.source_track.clone();
        return Ok(());
    }
    let p = mix
        .tracks
        .get_mut(&a.track_id)
        .ok_or("Track inexistente; o plano foi rejeitado")?;
    match (a.processor.as_str(), a.parameter.as_str()) {
        ("gain", "gain") => update(&mut p.gain, a, -60.0, 12.0),
        ("pan", "pan") => update(&mut p.pan, a, -1.0, 1.0),
        ("pan", "width") => update(&mut p.width, a, 0.0, 2.0),
        ("gain", "mute") => toggle(&mut p.mute, a),
        ("gain", "solo") => toggle(&mut p.solo, a),
        ("reverb", "send") => update(&mut p.send, a, 0.0, 1.0),
        ("compressor", "enabled") => toggle(&mut p.compressor.enabled, a),
        ("compressor", "threshold") => update(&mut p.compressor.threshold, a, -60.0, 0.0),
        ("compressor", "ratio") => update(&mut p.compressor.ratio, a, 1.0, 20.0),
        ("compressor", "attack") => update(&mut p.compressor.attack, a, 0.1, 200.0),
        ("compressor", "release") => update(&mut p.compressor.release, a, 10.0, 2000.0),
        ("compressor", "makeup") => update(&mut p.compressor.makeup, a, 0.0, 18.0),
        ("compressor", "mix") => update(&mut p.compressor.mix, a, 0.0, 1.0),
        ("saturation", "drive") => update(&mut p.saturation.drive, a, 0.0, 24.0),
        ("saturation", "mix") => update(&mut p.saturation.mix, a, 0.0, 1.0),
        ("saturation", "output") => update(&mut p.saturation.output, a, -24.0, 6.0),
        ("sidechain", "threshold") => update(&mut p.sidechain.threshold, a, -60.0, 0.0),
        ("sidechain", "amount") => update(&mut p.sidechain.amount, a, 0.0, 18.0),
        ("sidechain", "attack") => update(&mut p.sidechain.attack, a, 0.1, 100.0),
        ("sidechain", "release") => update(&mut p.sidechain.release, a, 10.0, 2000.0),
        ("eq", parameter) => {
            let parts: Vec<_> = parameter.split('.').collect();
            if parts.len() != 2 {
                return Err("Parâmetro EQ desconhecido".into());
            }
            let i = parts[0].parse::<usize>().map_err(|_| "Banda EQ inválida")?;
            let b = p.eq.get_mut(i).ok_or("Banda EQ inexistente")?;
            match parts[1] {
                "frequency" => update(&mut b.frequency, a, 20.0, 20000.0f64.min(sr as f64 * 0.475)),
                "gain" => update(&mut b.gain, a, -18.0, 18.0),
                "q" => update(&mut b.q, a, 0.1, 12.0),
                "enabled" => toggle(&mut b.enabled, a),
                _ => Err("Parâmetro EQ desconhecido".into()),
            }
        }
        _ => Err("Processor ou parâmetro desconhecido".into()),
    }
}
pub fn validate_mix(mix: &Mix, sr: u32) -> Result<()> {
    crate::console::validate(&mix.console, &mix.tracks)?;
    for (id, state) in &mix.vocal.tracks {
        if !mix.tracks.contains_key(id) { return Err("Vocal track inexistente".into()); }
        crate::vocal::validate(state)?;
        if state.context.as_ref().is_some_and(|x| x == id || !mix.tracks.contains_key(x)) { return Err("Contexto vocal inválido".into()); }
    }
    if mix.vocal.lead.as_ref().is_some_and(|x| !mix.tracks.contains_key(x)) { return Err("Lead inexistente".into()); }

    crate::mastering::validate_state(&mix.mastering, sr)?;
    crate::master_plan::validate_target(&mix.master_target)?;
    range(sr as f64, 44100.0, 48000.0)?;
    range(mix.master, -60.0, 12.0)?;
    range(mix.reverb.decay, 0.2, 6.0)?;
    range(mix.reverb.predelay, 0.0, 250.0)?;
    range(mix.reverb.damping, 0.0, 0.95)?;
    range(mix.reverb.wet, 0.0, 1.0)?;
    if mix.buses.len() != BUS_IDS.len() || BUS_IDS.iter().any(|id| !mix.buses.contains_key(*id)) {
        return Err("A mix deve conter os quatro buses conhecidos".into());
    }
    for bus in mix.buses.values() {
        range(bus.gain, -60.0, 12.0)?;
    }
    for (track, bus) in &mix.routing {
        if !mix.tracks.contains_key(track) || !BUS_IDS.contains(&bus.as_str()) {
            return Err("Roteamento de bus inválido".into());
        }
    }
    for (key, offsets) in &mix.macro_offsets {
        let (track, name) = key.split_once(':').ok_or("Registro de macro inválido")?;
        if !mix.tracks.contains_key(track)
            || !crate::macros::MACRO_NAMES.contains(&name)
            || offsets.len() > 300
        {
            return Err("Registro de macro desconhecido".into());
        }
        let mut unique = std::collections::HashSet::new();
        for offset in offsets {
            range(offset.amount, -10000.0, 10000.0)?;
            if crate::macros::numeric_value(
                mix,
                &offset.track_id,
                &offset.processor,
                &offset.parameter,
            )
            .is_none()
                || !unique.insert((&offset.track_id, &offset.processor, &offset.parameter))
            {
                return Err("Contribuição de macro inválida".into());
            }
        }
    }
    for (track, base) in &mix.macro_bases {
        if !mix.tracks.contains_key(track) {
            return Err("Base de macro referencia track inexistente".into());
        }
        // Validate a stored baseline with the same closed DSP schema, without recursion.
        let mut isolated = Mix::default();
        isolated.tracks = mix.tracks.clone();
        isolated.tracks.insert(track.clone(), base.clone());
        validate_mix(&isolated, sr)?;
    }
    for (track, values) in &mix.macro_values {
        if !mix.tracks.contains_key(track) {
            return Err("Macro referencia track inexistente".into());
        }
        for (name, value) in values {
            if !crate::macros::MACRO_NAMES.contains(&name.as_str()) {
                return Err("Macro desconhecida".into());
            }
            range(*value, 0.0, 1.0)?;
        }
    }
    for (id, p) in &mix.tracks {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err("ID de track inválido".into());
        }
        range(p.gain, -60.0, 12.0)?;
        range(p.pan, -1.0, 1.0)?;
        range(p.width, 0.0, 2.0)?;
        range(p.send, 0.0, 1.0)?;
        if p.eq.len() != 8 {
            return Err("A cadeia deve ter oito filtros EQ".into());
        }
        for (i, e) in p.eq.iter().enumerate() {
            let expected = match i {
                0 => "highpass",
                1 => "lowpass",
                2 => "lowshelf",
                3 => "highshelf",
                _ => "peaking",
            };
            if e.kind != expected {
                return Err("Tipo de EQ inválido".into());
            }
            range(e.frequency, 20.0, 20000.0f64.min(sr as f64 * 0.475))?;
            range(e.gain, -18.0, 18.0)?;
            range(e.q, 0.1, 12.0)?;
        }
        let c = &p.compressor;
        range(c.threshold, -60.0, 0.0)?;
        range(c.ratio, 1.0, 20.0)?;
        range(c.attack, 0.1, 200.0)?;
        range(c.release, 10.0, 2000.0)?;
        range(c.makeup, 0.0, 18.0)?;
        range(c.mix, 0.0, 1.0)?;
        range(p.saturation.drive, 0.0, 24.0)?;
        range(p.saturation.mix, 0.0, 1.0)?;
        range(p.saturation.output, -24.0, 6.0)?;
        range(p.sidechain.threshold, -60.0, 0.0)?;
        range(p.sidechain.amount, 0.0, 18.0)?;
        range(p.sidechain.attack, 0.1, 100.0)?;
        range(p.sidechain.release, 10.0, 2000.0)?;
        if let Some(s) = &p.sidechain.source {
            if s == id || !mix.tracks.contains_key(s) {
                return Err("Sidechain inexistente".into());
            }
        }
    }
    Ok(())
}
pub fn validate_plan(project: &Project, plan: &MixPlan) -> Result<(Mix, Vec<Action>)> {
    if plan.actions.len() > 300
        || plan.goal.len() > 4000
        || plan.summary.len() > 6000
        || plan.plan_id.len() > 128
    {
        return Err("Plano excede os limites".into());
    }
    let mut mix = project.mix.clone();
    let mut automation = project.automation.clone();
    for a in &plan.actions {
        if a.start.is_some() || a.end.is_some() {
            let (start, end) = a.start.zip(a.end).ok_or("Região incompleta")?;
            range(start, 0.0, project.duration())?;
            range(end, 0.0, project.duration())?;
            if end <= start
                || a.track_id == "master"
                || !mix.tracks.contains_key(&a.track_id)
                || !matches!(
                    (a.processor.as_str(), a.parameter.as_str()),
                    ("gain", "gain") | ("pan", "pan") | ("pan", "width") | ("reverb", "send")
                )
            {
                return Err("Automação de região inválida; use gain, pan, width ou send".into());
            }
            let mut test = mix.clone();
            apply_action(&mut test, a, project.sample_rate)?;
            automation.retain(|old| {
                !(old.track_id == a.track_id
                    && old.parameter == a.parameter
                    && old.start == a.start
                    && old.end == a.end)
            });
            automation.push(a.clone());
        } else {
            if a.processor == "macro" && plan.source != "MACRO ENGINE v1" {
                return Err("Posições de macro devem vir do motor determinístico de macros".into());
            }
            apply_action(&mut mix, a, project.sample_rate)?;
        }
    }
    // Record the actual bounded contribution made by a macro, so returning a
    // slider to neutral undoes its own colour even after reaching a DSP limit.
    let macro_actions: Vec<_> = plan
        .actions
        .iter()
        .filter(|a| a.processor == "macro")
        .collect();
    if !macro_actions.is_empty() {
        if macro_actions.len() != 1
            || plan.actions.first().map(|a| a.processor.as_str()) != Some("macro")
        {
            return Err("Transação de macro deve começar com uma única posição de controle".into());
        }
        let mut unique = std::collections::HashSet::new();
        if plan
            .actions
            .iter()
            .any(|a| !unique.insert((&a.track_id, &a.processor, &a.parameter)))
        {
            return Err(
                "Uma transação de macro não pode redefinir o mesmo parâmetro duas vezes".into(),
            );
        }
        let control = macro_actions[0];
        let key = format!("{}:{}", control.track_id, control.parameter);
        let mut offsets = project
            .mix
            .macro_offsets
            .get(&key)
            .cloned()
            .unwrap_or_default();
        for a in &plan.actions {
            let Some(before) =
                crate::macros::numeric_value(&project.mix, &a.track_id, &a.processor, &a.parameter)
            else {
                continue;
            };
            let Some(after) =
                crate::macros::numeric_value(&mix, &a.track_id, &a.processor, &a.parameter)
            else {
                continue;
            };
            let index = offsets.iter().position(|o| {
                o.track_id == a.track_id && o.processor == a.processor && o.parameter == a.parameter
            });
            let previous = index.map(|i| offsets[i].amount).unwrap_or(0.0);
            let updated = MacroOffset {
                track_id: a.track_id.clone(),
                processor: a.processor.clone(),
                parameter: a.parameter.clone(),
                amount: after - before + previous,
            };
            if let Some(i) = index {
                offsets[i] = updated;
            } else {
                offsets.push(updated);
            }
        }
        mix.macro_offsets.insert(key, offsets);
    }
    validate_mix(&mix, project.sample_rate)?;
    // Reject overlapping automation on one parameter instead of silently summing uncertain values.
    for (i, a) in automation.iter().enumerate() {
        let mut test = mix.clone();
        apply_action(&mut test, a, project.sample_rate)?;
        for b in automation.iter().skip(i + 1) {
            if a.track_id == b.track_id
                && a.parameter == b.parameter
                && a.start.unwrap() < b.end.unwrap()
                && b.start.unwrap() < a.end.unwrap()
            {
                return Err("Regiões de automação sobrepostas no mesmo parâmetro".into());
            }
        }
    }
    Ok((mix, automation))
}
pub fn apply(project: &mut Project, plan: &MixPlan) -> Result<()> {
    let (mix, automation) = validate_plan(project, plan)?;
    project.mix = mix;
    project.automation = automation;
    project.plans.push(plan.clone());
    project.snapshot(&plan.goal, Some(plan.clone()));
    Ok(())
}
fn eq(plan: &mut MixPlan, id: &str, band: usize, f: f64, g: f64, reason: &str) {
    for (param, val) in [("frequency", f), ("gain", g), ("enabled", 1.0)] {
        plan.actions
            .push(action(id, "eq", &format!("{band}.{param}"), val, reason));
    }
}
pub fn local_mix(p: &Project, style: &str) -> MixPlan {
    let style = style.to_ascii_uppercase();
    let mut plan = MixPlan::new(&format!("Local Mix · {style}"));
    plan.summary="Ponto de partida determinístico: balanço por papel, limpeza, compressão leve e espaço. Revise ouvindo antes de aplicar.".into();
    for t in &p.tracks {
        let target = match t.role.as_str() {
            "lead_vocal" => -18.0,
            "kick" | "snare" => -21.0,
            "bass" | "drums" => -22.0,
            "backing_vocal" => -27.0,
            _ => -25.0,
        };
        let gain = (target - t.metrics.active_rms_dbfs).clamp(-36.0, 6.0);
        plan.actions.push(action(
            &t.id,
            "gain",
            "gain",
            gain,
            "Gain staging por RMS ativo e papel musical",
        ));
        let hpf = match t.role.as_str() {
            "kick" | "bass" => 25.0,
            "lead_vocal" => 75.0,
            "backing_vocal" => 130.0,
            "guitar" => 90.0,
            "keys" | "synth" => 60.0,
            _ => 35.0,
        };
        plan.actions.push(action(
            &t.id,
            "eq",
            "0.frequency",
            hpf,
            "Remover subgraves fora do papel principal",
        ));
        plan.actions.push(action(
            &t.id,
            "eq",
            "0.enabled",
            1.0,
            "Limpeza conservadora",
        ));
        if t.metrics.crest_factor > 10.0
            && ["lead_vocal", "bass", "drums"].contains(&t.role.as_str())
        {
            for (param, v) in [
                ("enabled", 1.0),
                ("ratio", if style == "MODERN" { 3.0 } else { 2.0 }),
                (
                    "threshold",
                    (t.metrics.active_rms_dbfs + gain + 4.0).clamp(-40.0, -8.0),
                ),
                ("attack", if style == "PUNCHY" { 30.0 } else { 18.0 }),
            ] {
                plan.actions.push(action(
                    &t.id,
                    "compressor",
                    param,
                    v,
                    "Controle dinâmico leve, sem limiter",
                ));
            }
        }
        if t.role == "lead_vocal" {
            plan.actions.push(action(
                &t.id,
                "reverb",
                "send",
                if style == "INTIMATE" { 0.04 } else { 0.1 },
                "Ambiência discreta no bus compartilhado",
            ));
        }
        if style == "WARM" && ["bass", "guitar", "keys", "other"].contains(&t.role.as_str()) {
            plan.actions.push(action(
                &t.id,
                "saturation",
                "drive",
                5.0,
                "Harmônicos suaves",
            ));
            plan.actions
                .push(action(&t.id, "saturation", "mix", 0.18, "Cor sutil"));
        }
    }
    for t in &p.tracks {
        if t.channels == 2
            && ["guitar", "backing_vocal", "keys", "synth", "other"].contains(&t.role.as_str())
        {
            let width = match style.as_str() {
                "WIDE" => 1.3,
                "INTIMATE" => 0.8,
                _ => 1.0,
            };
            plan.actions.push(action(
                &t.id,
                "pan",
                "width",
                width,
                "Campo estéreo conforme a direção; preserve compatibilidade mono",
            ));
        }
    }
    for role in ["guitar", "backing_vocal"] {
        let tracks: Vec<_> = p.tracks.iter().filter(|t| t.role == role).collect();
        if tracks.len() > 1 {
            for (i, t) in tracks.iter().enumerate() {
                plan.actions.push(action(
                    &t.id,
                    "pan",
                    "pan",
                    {
                        let extent = match style.as_str() {
                            "WIDE" => 0.78,
                            "INTIMATE" => 0.28,
                            _ => 0.55,
                        };
                        if i % 2 == 0 {
                            -extent
                        } else {
                            extent
                        }
                    },
                    "Separação estéreo moderada de pares",
                ));
            }
        }
    }
    let pairs = masking(&p.tracks);
    let mut cleaned = std::collections::HashSet::new();
    for m in pairs {
        let a = p.tracks.iter().find(|t| t.id == m.a).unwrap();
        let b = p.tracks.iter().find(|t| t.id == m.b).unwrap();
        if a.role == "lead_vocal" || b.role == "lead_vocal" {
            let other = if a.role == "lead_vocal" { b } else { a };
            if !cleaned.insert(other.id.clone()) {
                continue;
            }
            eq(
                &mut plan,
                &other.id,
                6,
                2500.0,
                -1.2,
                "Possível sobreposição com a voz; corte estático suave",
            );
        }
    }
    if let (Some(k), Some(b)) = (
        p.tracks.iter().find(|t| t.role == "kick"),
        p.tracks.iter().find(|t| t.role == "bass"),
    ) {
        let mut a = action(
            &b.id,
            "sidechain",
            "source",
            0.0,
            "Kick como detector pre-fader do ducking",
        );
        a.source_track = Some(k.id.clone());
        plan.actions.push(a);
        plan.actions.push(action(
            &b.id,
            "sidechain",
            "amount",
            2.5,
            "Separar ataques do kick e sustentação do baixo",
        ));
    }
    plan.actions.push(action(
        "master",
        "master",
        "gain",
        -6.0,
        "Headroom inicial; medição renderizada ajustará o valor",
    ));
    plan
}
pub fn command(p: &Project, input: &str) -> Result<MixPlan> {
    let text = input
        .to_lowercase()
        .replace(['á', 'ã', 'â'], "a")
        .replace('ç', "c")
        .replace(['é', 'ê'], "e")
        .replace(['ó', 'ô', 'õ'], "o")
        .replace('ú', "u");
    let mut plan = MixPlan::new(input);
    plan.summary="Proposta do LOCAL MIX: interpretação por regras locais. Aplique somente depois do Preview.".into();
    let vocals: Vec<_> = p.tracks.iter().filter(|t| t.role == "lead_vocal").collect();
    let bass: Vec<_> = p.tracks.iter().filter(|t| t.role == "bass").collect();
    let backs: Vec<_> = p
        .tracks
        .iter()
        .filter(|t| t.role == "backing_vocal")
        .collect();
    let guitars: Vec<_> = p.tracks.iter().filter(|t| t.role == "guitar").collect();
    if text.contains("sax")
        && !p
            .tracks
            .iter()
            .any(|t| t.name.to_lowercase().contains("sax"))
    {
        return Err(
            "Não existe sax neste projeto. Selecione a track correta ou corrija seu papel.".into(),
        );
    }
    let vocal_intent = text.contains("vocal") || text.contains("voz") || text.contains("voice");
    if vocal_intent && vocals.is_empty() {
        return Err("Não encontrei Lead Vocal. Corrija o papel da track.".into());
    }
    if vocal_intent
        && (text.contains("frente")
            || text.contains("aproxima")
            || text.contains("forward")
            || text.contains("closer")
            || text.contains("perto")
            || text.contains("proxim"))
    {
        for t in &vocals {
            plan.actions.push(delta(
                &t.id,
                "gain",
                "gain",
                0.5,
                "Pequeno ajuste de primeiro plano",
            ));
            eq(
                &mut plan,
                &t.id,
                6,
                2900.0,
                0.8,
                "Presença sem grande aumento de volume",
            );
            let c = &p.mix.tracks[&t.id].compressor;
            plan.actions.push(action(
                &t.id,
                "compressor",
                "enabled",
                1.0,
                "Estabilizar a posição da voz",
            ));
            plan.actions.push(action(
                &t.id,
                "compressor",
                "ratio",
                c.ratio.max(2.4),
                "Controle moderado",
            ));
            if !text.contains("reverb") {
                plan.actions.push(action(
                    &t.id,
                    "reverb",
                    "send",
                    p.mix.tracks[&t.id].send * 0.8,
                    "Aproximar reduzindo um pouco a ambiência",
                ));
            }
        }
        for t in &guitars {
            eq(
                &mut plan,
                &t.id,
                6,
                2500.0,
                -1.2,
                "Abrir espaço para a voz com EQ estático; dynamic EQ não está disponível",
            );
        }
    }
    if text.contains("reverb") {
        let targets = if vocal_intent || text.contains("seca") {
            &vocals
        } else {
            return Err("Diga qual track deve receber a alteração de reverb".into());
        };
        let less = text.contains("reduz")
            || text.contains("menos")
            || text.contains("less")
            || text.contains("reduce");
        for t in targets {
            let old = p.mix.tracks[&t.id].send;
            let v = if less {
                (old * 0.7).max(if old > 0.0 { 0.02 } else { 0.0 })
            } else {
                (old + 0.07).min(0.6)
            };
            plan.actions.push(action(
                &t.id,
                "reverb",
                "send",
                v,
                if less {
                    "Reduzir send preservando alguma ambiência"
                } else {
                    "Aumentar send para o reverb compartilhado"
                },
            ));
        }
    }
    if (text.contains("menos compress") || text.contains("less compress")) && vocal_intent {
        for t in &vocals {
            plan.actions.push(action(
                &t.id,
                "compressor",
                "ratio",
                (p.mix.tracks[&t.id].compressor.ratio - 0.5).max(1.0),
                "Recuperar dinâmica vocal",
            ));
        }
    }
    if (text.contains("baixo") || text.contains("bass"))
        && (text.contains("agress") || text.contains("aggress"))
    {
        if bass.is_empty() {
            return Err("Não existe uma track com papel Bass".into());
        }
        for t in &bass {
            plan.actions.push(action(
                &t.id,
                "saturation",
                "drive",
                9.0,
                "Harmônicos para presença em caixas pequenas",
            ));
            plan.actions.push(action(
                &t.id,
                "saturation",
                "mix",
                0.35,
                "Mistura paralela de saturação",
            ));
            plan.actions.push(action(
                &t.id,
                "saturation",
                "output",
                -1.0,
                "Compensar parte do aumento percebido",
            ));
        }
    }
    if text.contains("kick")
        && (text.contains("sumiu") || text.contains("baixo") || text.contains("bass"))
    {
        let kick = p
            .tracks
            .iter()
            .find(|t| t.role == "kick")
            .or_else(|| p.tracks.iter().find(|t| t.role == "drums"))
            .ok_or("Não encontrei Kick nem Drums. Corrija o papel da stem de bateria.")?;
        let b = bass.first().ok_or("Não encontrei o Bass")?;
        let mut a = action(
            &b.id,
            "sidechain",
            "source",
            0.0,
            if kick.role == "kick" {
                "Ducking do baixo acionado pelo kick pre-fader"
            } else {
                "Drums como detector pre-fader: a stem inclui a bateria inteira; o ducking pode responder também à caixa"
            },
        );
        a.source_track = Some(kick.id.clone());
        plan.actions.extend([
            a,
            action(
                &b.id,
                "sidechain",
                "amount",
                4.0,
                "Liberar espaço durante os ataques do kick",
            ),
        ]);
    }
    if text.contains("lama") || text.contains("mud") {
        if guitars.is_empty() {
            return Err("Não encontrei Guitars".into());
        }
        for t in &guitars {
            eq(
                &mut plan,
                &t.id,
                4,
                300.0,
                -2.0,
                "Reduzir acúmulo de low-mids na guitarra",
            );
        }
    }
    if text.contains("quente") || text.contains("warm") {
        for t in &p.tracks {
            if ["guitar", "keys", "bass", "synth", "other"].contains(&t.role.as_str()) {
                plan.actions.extend([
                    action(&t.id, "saturation", "drive", 5.0, "Harmônicos suaves"),
                    action(&t.id, "saturation", "mix", 0.2, "Cor paralela moderada"),
                ]);
            }
        }
    }
    if (text.contains("bateria") || text.contains("drum"))
        && (text.contains("punch") || text.contains("impacto"))
    {
        let targets: Vec<_> = p
            .tracks
            .iter()
            .filter(|t| ["drums", "kick", "snare", "percussion"].contains(&t.role.as_str()))
            .collect();
        if targets.is_empty() {
            return Err("Não encontrei uma stem de bateria; corrija o papel da track".into());
        }
        for t in targets {
            let macro_plan = crate::macros::macro_plan(p, &t.id, "punch", 0.75)?;
            plan.actions.extend(
                macro_plan
                    .actions
                    .into_iter()
                    .filter(|a| a.processor != "macro"),
            );
        }
    }
    let chorus = text.contains("refrao") || text.contains("chorus") || text.contains("contraste");
    let widen = (text.contains("abre")
        || text.contains("abri")
        || text.contains("widen")
        || text.contains("open")
        || text.contains("spread"))
        && (text.contains("backs") || text.contains("backing"));
    if chorus || widen {
        let targets: Vec<_> = if !backs.is_empty() {
            backs.clone()
        } else if chorus {
            p.tracks
                .iter()
                .filter(|t| {
                    ["other", "guitar", "keys", "synth", "drums"].contains(&t.role.as_str())
                })
                .collect()
        } else {
            vec![]
        };
        if targets.is_empty() {
            return Err("Defina Backing Vocals para abrir os backs, ou stems musicais para criar contraste no refrão.".into());
        }
        let section = if chorus {
            Some(p.sections.iter().find(|s|s.name.to_lowercase().contains("refr")||s.name.to_lowercase().contains("chorus")).ok_or("Marque o início e fim do refrão em Regiões antes de pedir contraste. Não vou inventar timestamps.")?)
        } else {
            None
        };
        for (i, t) in targets.iter().enumerate() {
            let mut a = if t.channels == 2 {
                action(
                    &t.id,
                    "pan",
                    "width",
                    1.4,
                    "Abrir o campo estéreo dos backs",
                )
            } else if targets.len() > 1 && targets.iter().all(|t| t.role == "backing_vocal") {
                action(
                    &t.id,
                    "pan",
                    "pan",
                    if i % 2 == 0 { -0.75 } else { 0.75 },
                    "Distribuir vozes de apoio no panorama",
                )
            } else if chorus {
                action(
                    &t.id,
                    "reverb",
                    "send",
                    (p.mix.tracks[&t.id].send + 0.04).min(0.4),
                    "Mais espaço apenas no refrão; origem mono permanece mono",
                )
            } else {
                return Err("Há apenas um back mono: importe um par ou uma stem estéreo para criar abertura real.".into());
            };
            if let Some(s) = section {
                a.start = Some(s.start);
                a.end = Some(s.end);
            }
            plan.actions.push(a);
            if let Some(s) = section {
                let mut a = delta(
                    &t.id,
                    "gain",
                    "gain",
                    1.0,
                    "Mais suporte somente no refrão; fades de 50 ms nas bordas",
                );
                a.start = Some(s.start);
                a.end = Some(s.end);
                plan.actions.push(a);
            }
        }
    }
    if plan.actions.is_empty() {
        return Err("Não interpretei esse comando no LOCAL MIX. Tente: vocal mais pra frente; baixo mais agressivo; mais reverb no vocal; abre os backs; tira lama da guitarra. Para instruções livres, configure a IA online.".into());
    }
    validate_plan(p, &plan)?;
    Ok(plan)
}
pub fn suggestions(p: &Project) -> Vec<Suggestion> {
    let mut out = vec![];
    for m in masking(&p.tracks) {
        let a = p.tracks.iter().find(|t| t.id == m.a).unwrap();
        let b = p.tracks.iter().find(|t| t.id == m.b).unwrap();
        let text = if a.role == "kick" || b.role == "kick" {
            "o kick sumiu atras do baixo"
        } else {
            "traz o vocal mais pra frente"
        };
        if let Ok(plan) = command(p, text) {
            out.push(Suggestion{title:format!("{} × {}",a.name,b.name),detail:format!("Possível sobreposição: {:.0}–{:.0} Hz. Estimativa das stems de origem; compare ouvindo.",m.region[0],m.region[1]),confidence:"Medium".into(),plan});
        }
    }
    if p.tracks
        .iter()
        .any(|t| t.role == "bass" && t.metrics.low_energy_ratio > 0.65)
    {
        if let Ok(plan) = command(p, "baixo mais agressivo") {
            out.push(Suggestion{title:"Tradução do baixo".into(),detail:"Pouca energia acima dos graves. Saturação pode ajudar em alto-falantes pequenos.".into(),confidence:"Experimental".into(),plan});
        }
    }
    out
}
pub fn explain(p: &Project) -> String {
    let v = &p.versions[p.version_index];
    let mut s = format!("Versão: {}\n", v.name);
    if let Some(plan) = &v.plan {
        for a in &plan.actions {
            let name = if a.track_id == "master" {
                "Master"
            } else if BUS_IDS.contains(&a.track_id.as_str()) {
                match a.track_id.as_str() {
                    "drum_bus" => "DRUM BUS",
                    "vocal_bus" => "VOCAL BUS",
                    "fx_bus" => "FX BUS",
                    _ => "MUSIC BUS",
                }
            } else {
                p.tracks
                    .iter()
                    .find(|t| t.id == a.track_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Track removida")
            };
            s.push_str(&format!(
                "\n{} · {} / {} · {} {:.2}\n{}",
                name, a.processor, a.parameter, a.operation, a.value, a.reason
            ));
            if let Some(start) = a.start {
                s.push_str(&format!(
                    " · região {:.2}–{:.2}s",
                    start,
                    a.end.unwrap_or(start)
                ));
            }
        }
    } else {
        s.push_str("Nenhum Mix Plan aplicado nesta versão.")
    }
    s
}
