# Separação de stems: integração

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

Backend reutilizado: StemPilot CPU HTDemucs 4s f16, 83.994.361 bytes, SHA256 `72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064`. Provedor existente `StemSeparationEngine`/`CpuEngine`, sem API paga ou CUDA. O modelo e sua licença MIT são provisionados durante build e empacotados; não há download ao abrir a DAW.

Evento → fonte segura → recorte/gain/fades renderizados em float → hash do input + modelo + versão de engine + parâmetros → inferência/resume ou cache de quatro WAVs com hashes → seleção ou soma opcional → verificação de duração/estéreo → novas pistas e clips no start original → mute opcional → snapshot único → persistência e grafo real. Uma mudança concorrente de projeto impede a aplicação. Cancelamento pré-commit preserva o projeto. Cache tem limpeza por orçamento de 1,5 GiB, preservando job atual. Um job pesado e um worker neste fluxo; mínimo de memória é checado.

Sem Folder Track visual ainda. Original continua em disco e no projeto. Ganho/fades do evento entram na separação, portanto a identidade do cache acompanha o áudio efetivamente processado. Não há comparação de timbre/modelo com o Cubase nem modo MDX integrado. Standard e HQ compartilham overlap 25%; FAST usa 10%. “HQ” não é evidência de melhoria perceptiva.

Testes: core/tests/stem_studio.rs verifica alinhamento, mute, undo, reopen, rejeição de duração errada, defaults antigos e fonte intacta com stems sintéticas. O gate nativo usa inferência verdadeira do modelo empacotado e evento sintético de 75 ms para verificar o caminho, não qualidade musical.

A validação de espaço verifica também o volume do cache. A limpeza por orçamento considera jobs cancelados/fracassados, após liberação da inferência, evitando acumulação indefinida de tentativas.

Transação: o importador legado gera snapshots internos e altera mixes em versões anteriores. A integração restaura o histórico anterior intacto antes de publicar um único snapshot. O teste exige histórico idêntico antes do commit e um único passo para restaurar o original. O limite de 24 pistas é conferido antes da inferência e também na inserção.

## PCM/MDX recuperado e decisão de integração

Inspeção somente de código no commit-base `3822fa255bbadb3897658f174ddb61e6c9af1495`:

| Componente PCM | Implementação observada | Consequência nesta candidata |
|---|---|---|
| `pcm/turbo_engine.py` | Engine 0.3.1; audio-separator 0.45.0; UVR-MDX-NET-Inst_HQ_3.onnx; ambiente Python isolado | Encontrado em outro módulo, mas não empacotado na YCS |
| `pcm/separator_worker.py` | JSON-lines sequencial; ORT com limite de threads; CPU/DirectML/CUDA solicitáveis e evidência de providers executados | O protocolo é reutilizável; a troca de backend exige testes próprios |
| Modelo/output | Dois resultados, vocal e instrumental; WAV a 22050 Hz; MDX overlap 10%, denoise desativado | Não equivale à separação de quatro categorias nem à saída 44.1/48 kHz desta DAW |
| Sessão quente | Reuso do modelo quando configuração permanece igual; SHA256 dos pesos em receipt | Evita carga repetida, mas não prova ganho de qualidade ou compatibilidade do cache YCS |
| `pcm/turbo_session.py` | Processo separado, lock, staging por job, validação de duração, hash, publicação do receipt; timeout e reinício em falha | Há contratos úteis de isolamento/recuperação já existentes |
| Dependências | audio-separator, ONNX Runtime, Torch, soundfile e pesos separados | Não adicionados automaticamente ao runtime leve empacotado |

A taxa de saída 22050 Hz e o contrato de duas stems foram observados no código, não inferidos de nomes. A candidata mantém o HTDemucs existente para o fluxo de quatro stems. Não habilita um botão “Vocal Fast” sem provider integrado, licença/hash de pesos definidos, teste offline e comparação de duração, estéreo, memória e qualidade. Nenhum corpus ou DNA pessoal foi lido para essa auditoria.

A distribuição dos pesos HTDemucs utilizados declara MIT em https://huggingface.co/datasets/Retrobear/demucs.cpp e identifica a origem dos pesos. O aviso Meta preservado corresponde a https://github.com/facebookresearch/demucs/blob/main/LICENSE. O pacote inclui esse aviso e fixa o SHA256; não inclui recursos Steinberg.
