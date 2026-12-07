# Composição MIDI e Composer DNA

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

O PCM continua no worker isolado existente. Golden é somente leitura, com validação de hash; ausência de modelo aprovado mantém composição independente explicitamente rotulada. Quatro testes do worker passaram: determinismo, parâmetros desconhecidos rejeitados, modelo não aprovado preservado e composição independente sem usar o modelo pessoal.

Novo pattern-engine gera notas determinísticas por seed, probabilidade, velocity e ratchets. Painel com quatro linhas/16 passos, swing e conversão explícita para MIDI. Para instrumento não percussivo, graus de escala geram tríades/inversões em preview; inserir acrescenta notas ao track existente e usa o undo real. Nenhuma dessas regras é apresentada como aprendizagem do DNA.

Não implementados: Chord Track temporal, follow chord não destrutivo, articulation lanes, Expression Maps, Score Editor, MIDI Remote/MIDI 2.0 completo, bateria por samples e variações estruturais de pattern. Os instrumentos leves, import/export MIDI e integração PCM pré-existentes permanecem.

## Preservação verificável do modelo pessoal

`composer/worker.py` aceita somente o esquema `symbolic-composer-dna-v1`, limita o arquivo a 24 MiB, confere o SHA256 aprovado antes de interpretar JSON e confere novamente depois da composição. O worker não contém uma operação de treino. Parâmetros de Intent são permitidos por lista explícita; `train` e outros campos desconhecidos são rejeitados. A operação independente ignora o caminho pessoal antes mesmo de abrir o arquivo.

O processo Python usa `-I`, recebe JSON por stdin e devolve notas/receipt; a build release exige o worker e runtime empacotados e não pode usar o diretório-fonte de desenvolvimento. O teste Windows valida composição independente, MIDI editado, áudio diferente após alteração de pitch, retorno exato no undo/redo, exportação e reabertura. Isso preserva o mecanismo, mas não homologa a qualidade do Golden pessoal, que ficou fora do CI.

Patterns usam LCG determinístico com seed e probabilidade por step; ratchets subdividem o passo. Os acordes são tríades diatônicas com inversão por oitava. Esses mecanismos acrescentam notas somente após a ação de inserir; não alteram o arquivo Golden, não executam aprendizagem e não substituem decisões de voicing existentes.
