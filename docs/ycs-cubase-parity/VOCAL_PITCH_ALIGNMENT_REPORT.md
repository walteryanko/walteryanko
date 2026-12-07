# Voz e alinhamento: capacidades existentes

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

O código recuperado tem análise YIN em `core/src/vocal/analysis.rs`, estados/curvas de correção e processamento em `processor.rs`, além de exportação e A/B no Vocal Studio. Ele foi preservado, não substituído por um suposto VariAudio.

`core/src/vocal/timing.rs` declara e implementa correlação limitada de envelopes de frase. Pesquisa atrasos globais de -20 a +20 quadros, com resolução de 20 ms e intensidade controlável. Não é alinhamento de fonemas, palavra a palavra ou time stretch segmentado.

Nesta entrega o ganho de integração é que stems do evento passam a ser pistas da sessão, disponíveis ao Vocal Studio existente. Editor de pitch por notas com split/glue de segmentos, formantes, Chord Track e comparação cega continuam pendentes. Nenhuma alteração foi feita nos algoritmos vocais para anunciar melhora não medida.

## Contratos realmente presentes

| Caminho | Algoritmo/limite observado | Teste existente relevante |
|---|---|---|
| Pitch detection | YIN em janelas de 480 samples a 12 kHz; análise de voiced e confiança | `yin_known_frequency_and_confidence`, `yin_silence_low_confidence` |
| Pitch target | Escala/tonic/máscara; só corrige quadros voiced com confiança ≥0.85; correção limitada a ±100 cents antes da intensidade | `low_confidence_never_corrected`, `natural_pitch_moves_towards_target` |
| Pitch DSP | Dois cursores com crossfade periódico, janela de 50 ms e leitura interpolada | Teste de deslocamento de tom sintético; não prova preservação de formantes |
| Região | Mix wet com transições de 15 ms; fora da região o sample original é devolvido | `region_keeps_outside_exact` |
| Bypass | Estado neutro e módulo desabilitado conservam samples exatamente | `neutral_and_module_bypass_are_exact` |
| Tighten | Correlação normalizada do envelope; rejeita confiança <0.55; mínimo 25 frames; Natural/Tight/Very Tight aplicam 50/80/100% do deslocamento global | `timing_aligns_phrase_envelope`, `offset_is_real_and_bounded` |
| Rider/de-esser | Curvas limitadas e processamento de banda; escuta da diferença removida | `rider_bounded_and_reduces_phrase_variance`, `deesser_attenuates_highs_and_listen_is_difference` |
| Persistência/render | Estado vocal e curvas serializados; renderer de bus usa o mesmo DSP | `curves_roundtrip_is_deterministic`, `legacy_mix_defaults_and_vocal_project_reopen`, `native_renderer_and_vocal_bus_use_same_dsp` |

Esses testes estavam entre os 210 testes Rust aprovados no primeiro run Windows 38424934715. Esse run falhou depois na compilação da nova integração Tauri; portanto esse resultado não aprova o instalador. Sinais sintéticos e contratos de DSP não são escuta cega, qualidade de voz cantada real ou equivalência VariAudio. Não existe editor completo de segmentos de notas/formantes nesta entrega.
