> Registro histórico das etapas anteriores. Para a continuação dev.8 de 2026-10-16, veja [WORKFLOW_DEV8.md](WORKFLOW_DEV8.md) e o inventário estático Cubase.

# Estado da entrega

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

Código preservado na branch work/ycs-cubase-parity-20261013. Consulte WINDOWS_RELEASE_QA.md, o workflow e os manifestos, que trazem o resultado real da compilação/empacotamento. Documentação não substitui os testes.

**Candidata publicada: 1.0.0-dev.6.** Build do commit `dc7beabd44a0a33619500c9384da1c4037901fc6`, aprovado no [workflow 38429940133](https://github.com/walteryanko/personal-composition-model/actions/runs/38429940133). [Release com Setup, Portable, hashes, manifesto e evidências](https://github.com/walteryanko/personal-composition-model/releases/tag/ycs-music-daw-1.0.0-dev.6), publicada em 2026-10-13 às 16:55:03 UTC.

Resultado observado: 210 testes Rust passaram, 7 opcionais ficaram ignored; 35 testes Node e 4 Python passaram; browser, sessão musical real, E2E portable/instalado, janela nativa, fechamento e desinstalação passaram. A inferência por evento e seu undo/redo/reopen passaram no executável empacotado. Isso valida os fluxos testados e não representa homologação física, qualidade musical ou paridade total com Cubase.

Os documentos atualizados após o build registram a execução final; os documentos dentro do pacote refletem o commit compilado. Os binários e o manifesto permanecem vinculados ao commit acima. Evidência estruturada: `evidence/windows-release-observation.json`.

A alteração atende incrementos reais de UX, composição e stems. Os recursos não concluídos são enumerados na matriz e em KNOWN_LIMITATIONS.md; não foram representados como disponíveis.

## Critérios de aceite da missão

| Fluxo solicitado | Entrega nesta candidata | Evidência e limite |
|---|---|---|
| 1. Abrir projeto | Preservado | Gate nativo open/reopen; projetos pessoais não enviados |
| 2. Criar pista | Preservado | Instrumentos internos e importação |
| 3. Reflexos de teclado/mouse | Parcial ampliado | Registry, preset opt-in, foco, gestos e testes browser; ver matrizes |
| 4. Criar/editar MIDI | Ampliado | Piano roll transacional; gate compara áudio real editado/undo/redo |
| 5. Patterns | Implementado em escopo 4×16 | Probability, velocity, swing, ratchets e MIDI determinístico |
| 6. Acordes | Parcial | Graus/inversões geram MIDI; não há Chord Track |
| 7. Importar áudio | Preservado | WAV/FLAC/MP3 existentes |
| 8. Separar quatro stems | Integrado por evento | Provider real e modelo empacotado; gate nativo obrigatório |
| 9. Editar stems | Integrado ao modelo de pistas | Recorte/movimento/fades/mute; sem warp completo |
| 10. Processar vocais | Motor existente preservado | Nova qualidade perceptiva e editor por notas não homologados |
| 11. Alinhar doubles | Parcial existente | Offset por envelope; sem alinhamento fonético/warp |
| 12. Efeitos offline | Parcial existente | Clip gain/fades e processamento vocal; sem rack DOP completo |
| 13. Automação | Parcial existente | Estado DSP real; sem modos Touch/Latch completos |
| 14. Mixar | Preservado | Mixer/DSP internos; não há host VST3 |
| 15. Masterizar | Preservado | Pipeline e medição existentes; qualidade perceptiva não reavaliada |
| 16. Compor por PCM | Preservado | Testes independentes; Golden pessoal não foi usado no CI |
| 17. Preservar Composer DNA | Preservado no código | Somente leitura/hash aprovado; nenhum retraining |
| 18. Salvar | Gate nativo | Snapshot e persistência reais |
| 19. Fechar | Gate instalado | Saída graciosa da janela nativa |
| 20. Reabrir | Gate nativo | MIDI/clips/stems persistidos; não valida todos os projetos do usuário |
| 21. Exportar áudio | Gate nativo | WAV não silencioso, FLAC PCM24 exato e MP3 decodificado/medido |

Um gate descrito aqui é um requisito, não um resultado antecipado. O resultado de execução é registrado em WINDOWS_RELEASE_QA.md e no workflow correspondente. Não se calcula uma porcentagem única de paridade: o número de testes não mede qualidade sonora, familiaridade total, latência ou cobertura de recursos do Cubase.
