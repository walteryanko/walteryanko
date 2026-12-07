# Benchmark de stems: estado da evidência

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

Não há saídas Cubase fornecidas nem stems isoladas de músicas autorizadas nesta execução. Não há SDR/SI-SDR, ranking perceptivo ou alegação de superioridade Cubase × YCS.

| Medição | Estado |
|---|---|
| Modelo incluído/hash | Verificado localmente e no gate Windows da dev.6 |
| Duração/alinhamento/estéreo/mute/undo | PASS no core e E2E Windows da dev.6 |
| Tempo total do evento de QA no Portable | 24,5483824 s; Windows CI, fixture sintética de 75 ms |
| Tempo total do evento de QA no instalado | 0,1796035 s; mesma identidade, elegível a reuso do cache |
| 15/60/180 s no Lenovo i5-7200U | Pendente: hardware não acessível |
| CPU/RAM/dropouts no Lenovo | Pendente |
| Qualidade musical/voz/graves/transientes | Pendente de áudio e escuta controlada |

Protocolo futuro: entradas autorizadas idênticas, offsets em samples conferidos, loudness igualado somente para a escuta e registrado separadamente. Mesma seleção de categorias; comparar wall time e pico RAM sem confundir cloud e Lenovo. Usar métricas com referência somente quando houver fontes isoladas conhecidas. Os scripts separation-bench.py/.ps1 existentes medem execução real; não extrapolar o teste de 75 ms para faixas completas.

A medição `event_separation_seconds` engloba a operação completa. Portable e instalado usam a mesma identidade de áudio/modelo, portanto a segunda execução pode usar cache validado. Não interpretar esse tempo como inferência fria nem comparar esses dois números como desempenho de modelos diferentes.

Resultados extraídos do log do [run 38429940133](https://github.com/walteryanko/personal-composition-model/actions/runs/38429940133), commit `dc7beabd44a0a33619500c9384da1c4037901fc6`. Host Microsoft Windows Server 2025, imagem `windows-2025-vs2026` versão `20260925.250.1`; não é o Lenovo. Modelo verificado no CI com o SHA256 documentado. E2E portable e instalado confirmaram quatro pistas, mute, undo/redo e reabertura; o core verificou alinhamento/estéreo/duração. Não há inferência válida de throughput de uma música a partir desses tempos.
