# Mixer e DSP

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

A mudança preserva o mixer/DSP existente: processamento de tracks, buses, routing, ganho, pan, EQ, compressão, saturação, reverb, sidechain e automação tipada. Mastering e encoded export mantêm o renderer real e os gates WAV/FLAC PCM24/MP3 com decodificação de verificação.

Mute e solo da pista selecionada agora podem ser acionados por M/S no workspace musical via o mesmo comando manual/undo do mixer. F3 mantém o painel existente. Não foram copiados UltraShaper, PitchShifter, plugins, bibliotecas ou algoritmos Steinberg.

Continuam ausentes/sem homologação: host VST3, PDC completo, Control Room, ASIO próprio, matriz de moduladores e equivalência integral da MixConsole. A existência de um botão/atalho não foi usada como prova de áudio; a suíte nativa compara renders reais e exportações.

## Evidência de DSP preservado

| Contrato | Testes existentes |
|---|---|
| Bypass exato e parâmetros alteram samples | `legacy_default_and_all_modules_bypassed_are_bit_exact`, `input_trim_changes_real_samples_and_headroom`, `master_eq_changes_frequency_response` |
| Dinâmica e side/mid | `glue_compressor_applies_and_reports_gain_reduction`, `width_changes_side_and_preserves_mid`, `mono_low_end_attenuates_only_low_side_energy` |
| Clipping e limitação | `clipper_ceiling_and_report_are_actual_peak_reduction`, `limiter_uses_real_lookahead_and_preserves_length_after_compensation`, `limiter_controls_independently_measured_intersample_peaks` |
| Medição | Alinhamento EBU 3341, gates relativo/absoluto, silêncio com métricas nulas, true peak entre samples, invariância por chunks |
| Exportação | FLAC compara cada sample PCM24 nas duas taxas de projeto; MP3 precisa decodificar com duração preservada; falha/cancelamento não publica saída parcial |

Fontes: `core/tests/master_dsp.rs`, `master_loudness.rs`, `encoded_export.rs`. Passaram no primeiro run Windows, cujo aplicativo novo ainda foi rejeitado na etapa seguinte de compilação. Isso valida os contratos executados, sem estabelecer superioridade perceptiva sobre processadores comerciais ou certificar toda a implementação de uma norma.
