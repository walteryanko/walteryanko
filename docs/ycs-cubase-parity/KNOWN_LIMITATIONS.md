> Registro histórico das etapas anteriores. Para a continuação dev.8 de 2026-10-16, veja [WORKFLOW_DEV8.md](WORKFLOW_DEV8.md) e o inventário estático Cubase.

# Limitações e bloqueios

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

Não há paridade total com Cubase e esta não é uma release final homologada.

- Cubase não executado; pacote do Drive contém Crack. Hashes/assinaturas/licença dos binários não foram verificados.
- REA executado, mas análise incompleta por incompatibilidade do provedor de processos.
- Preset Cubase parcial, sem macros/XML e com F2 adaptado. Mute por nota MIDI ausente; multisseleção e drag entre pistas de áudio ausentes.
- Pattern 4×16 e acordes convertidos para MIDI; sem Chord Track, Expression Maps, Score, DAWproject ou MIDI Remote completo.
- Pitch Studio não equivale ao VariAudio. Tighten Stack existente usa offset de envelope, sem alinhamento fonético/warp.
- DOP completo, sampler, modulação geral, comping, MediaBay, VST3 e Control Room ainda não implementados.
- Separação usa HTDemucs existente; MDX não integrado, folder visual ausente e nenhum benchmark direto Cubase × YCS.
- Teste neural de 75 ms é uma verificação de integração, não qualidade musical, eficiência em músicas nem benchmark 15/60/180 s.
- Modelo agora aumenta o pacote em cerca de 84 MB antes da compressão. Nenhuma métrica de performance do Lenovo foi inventada.
- `muted` é um campo novo de clip. Versões antigas não preservam sua semântica.
- Frozen Composer DNA e corpus não foram enviados ao CI ou modificados. Não há evidência nova de qualidade composicional pessoal.

- Copiar/colar eventos de áudio é restrito à mesma pista; colar em outra pista mostra uma mensagem e não altera a sessão.
