# Perfil de 8 GB e performance

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

Mantido `YCS_LOW_RESOURCE_8GB`. Processamento neural fica fora do callback de áudio, com exclusão entre jobs. A separação por evento força um worker e mantém cache limitado. As fontes PCM existentes usam janelas em disco. Não houve autoload de modelos generativos; ACE-Step continua Disabled.

Medições disponíveis nesta sessão: compilação frontend concluída; modelo 83.994.361 bytes conferido; 35 testes frontend e 4 testes do worker concluídos. Esses números não medem latência nem qualidade de áudio.

Windows CI da dev.6: 210 testes Rust passaram (7 opcionais ignored), browser e E2E instalado/portable passaram. Operação de separação sintética de 75 ms: 24,5483824 s no primeiro E2E e 0,1796035 s no segundo, elegível a cache. Host Windows Server 2025; esses tempos não são benchmark de faixa completa ou do Lenovo. Ver STEM_SEPARATION_BENCHMARK.md para o escopo da medição.

Não medidos: startup/RAM idle, picos de RAM da inferência no Lenovo, CPU durante reprodução, latência física, dropouts, precisão em dispositivo ABNT2 e throughput de faixas de 15/60/180 s. Testes cloud/Windows CI não substituem o notebook. Build frontend emite aviso de bundle acima de 500 kB; não é prova de falha, mas permanece oportunidade de lazy loading.
