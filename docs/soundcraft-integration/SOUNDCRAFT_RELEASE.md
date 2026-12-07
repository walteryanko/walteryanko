# YCS Music DAW 1.0.0-dev.7 — candidato SoundCraft P0

**Status verificado em 15/10/2026: build Windows x64, testes do executável instalado e portátil, instalação, janela nativa, fechamento e desinstalação aprovados. Prerelease publicada; não é release estável.**

Commit da aplicação: `857ba55b427e139115ea70573747680714ac9f4a`. Base preservada: `8af3558bb2d2c32561694ad83fe8485c51cc9224` (dev.6). A atualização final destes relatórios é exclusivamente documental e não altera o código do pacote.

[Release e downloads](https://github.com/walteryanko/personal-composition-model/releases/tag/ycs-music-daw-1.0.0-dev.7) · [Workflow concluído](https://github.com/walteryanko/personal-composition-model/actions/runs/38679888324) · [PR #3](https://github.com/walteryanko/personal-composition-model/pull/3)

## Funcionalidades incorporadas

Console no mixer existente: buses adicionais, rotas sem ciclos, sends pré/pós, trim/fase/fader, automação Read/Bypass de volume/pan/sends, edição de pontos, persistência e undo/redo. Backend mantém o renderer YCS. Arquivos de origem permanecem imutáveis.

## Como usar

Abra uma sessão e o mixer. Expanda **Routing & automação**, crie um bus, selecione cada track e altere **Saída**. Configure sends (pré-fader também é pré-pan). Adicione pontos na curva ou no cursor e ajuste tempo/valor. **Aplicar console** valida, salva e torna a edição audível; **Reverter edição** descarta somente o rascunho. Undo/redo usam o histórico da sessão. O fader da curva é absoluto em dB; gain/trim existentes continuam multiplicativos. Uma curva Read pode prevalecer sobre o fader estático. Bypass volta aos valores estáticos. Sends somam sinal no destino; não criam reverb ou plugin.

Antes de abrir seus projetos principais, faça uma cópia. Sessões antigas são carregáveis; salvar com campos novos não garante abertura em builds anteriores. Nenhum modelo/corpus pessoal precisa ser alterado.

## Limites

Write/Touch/Latch/Trim ao vivo, PDC de plugins, VST3/CLAP, VCA, peak hold dedicado, seleção mono, novos inserts nos buses e multi-seleção de curvas não fazem parte da entrega. Qualidade sonora de novos plugins não foi alegada. Não houve treinamento.

O workflow existente criou NSIS e portátil, aprovou os gates e publicou a dev.7 às 04:46:59 UTC de 15/10/2026. A release dev.6 foi preservada. Não foram apagados artefatos anteriores nem reduzidos testes para publicar.

Validação física no i5-7200U/8 GB, captura/playback em dispositivo, ASIO e audição de clicks/dropouts permanecem pendentes. CI Windows não substitui esses ensaios.

## Instalação e validação física pendente

Obtenha o instalador `.exe` ou o ZIP portátil e `SHA256SUMS.txt` na release correspondente. Confira no PowerShell `Get-FileHash .\YCS-Music-DAW-Setup-1.0.0-dev.7.exe -Algorithm SHA256` contra o manifesto. O pacote não foi assinado digitalmente neste patch. Execute o instalador de usuário atual ou extraia **todo** o portátil antes de abrir `YCS Music DAW.exe`; runtime, modelos, codecs e notices devem permanecer junto do executável. O instalador usa o mecanismo existente de WebView2. Para desinstalar, use Aplicativos instalados do Windows; preserve separadamente seus diretórios de projetos.

No hardware-alvo, selecione explicitamente o dispositivo de áudio e teste playback/captura com duas fontes, EQ, bus, send e curva, incluindo seek/loop. Compare export com reprodução, salve, feche e reabra. Verifique hashes das fontes e teste undo/redo. Meça latência, CPU/RAM, dropouts e funcionamento com pouca memória antes de usar uma sessão crítica. Esses ensaios permanecem pendentes e não são substituídos pelo runner Windows.

## Evidência efetivamente observada

| Verificação | Resultado |
|---|---|
| Rust Windows, core + separation | 219 aprovados, 0 falhas, 7 ignorados preexistentes que exigem ensaios neurais específicos |
| Composer DNA Python | 4 aprovados; determinismo/editabilidade, parâmetros e modelo não autorizado |
| Contratos de interface | 35 aprovados |
| Chromium | Gate de gestos, foco e console aprovado; fixture de UI sem motor de áudio |
| Portátil e instalado | E2E real do backend empacotado aprovado em ambos; duas importações, gain/pan/EQ, bus/send/curva, undo/redo e reabertura por amostra, rejeição de edição obsoleta |
| Exportação | WAV, FLAC e MP3 aprovados nos dois executáveis empacotados; pico WAV registrado 0,169872716069221 |
| Componentes preservados | Composer empacotado, MIDI, edição de áudio, modelo de separação e separação real/eventos aprovados pelo gate existente |
| Instalador | Instalação em caminho com espaços/Unicode, recursos/licenças presentes, janela nativa aberta, fechamento normal e desinstalação aprovados |
| Hardware e áudio físico | Pendente; não houve audição, captura ou medição no i5-7200U/8 GB |

A janela foi aberta e fechada no executável instalado, mas o cenário do console foi exercitado pela entrada QA do backend real. O teste de gestos usa uma fixture controlada do frontend. Isso não constitui uma execução automatizada completa de todos os gestos da GUI até um dispositivo de áudio físico.

Log Actions preservado: [windows-final.log](soundcraft-evidence/windows-final.log). Metadados, etapas e digests: [windows-final-metadata.json](soundcraft-evidence/windows-final-metadata.json). O ZIP de evidências contém os relatórios JSON do portátil/instalado, smoke do instalador e transcript de build. Os 530 testes do SoundCraft foram executados separadamente em Linux; não são contabilizados como testes da YCS ou prova de hosting de plugins.

## Artefatos publicados e SHA-256

| Arquivo | Bytes | SHA-256 |
|---|---:|---|
| [SHA256SUMS.txt](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.7/SHA256SUMS.txt) | 304 | `5fdb0c9c7671c28429856826b714a1d3eeb18bfc89f36a6c6622c5eb5446842f` |
| [WINDOWS-BUILD-MANIFEST.json](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.7/WINDOWS-BUILD-MANIFEST.json) | 1470 | `39f747ceadd9d05d492dfdc0d1865e8d3cb6a14546f13d72845fed40825cc7cf` |
| [YCS-Music-DAW-Portable-1.0.0-dev.7.zip](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.7/YCS-Music-DAW-Portable-1.0.0-dev.7.zip) | 112921511 | `bccb05204e7cb4fbd7858b6987a55a8cac09a4bb808d47a4b734ce6987139963` |
| [YCS-Music-DAW-Setup-1.0.0-dev.7.exe](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.7/YCS-Music-DAW-Setup-1.0.0-dev.7.exe) | 105634895 | `609bbca9763fd3dde35ad1df7572fd498489a07d63e5763bb66bdac7b9e1e8b8` |
| [YCS-Windows-Evidence-1.0.0-dev.7.zip](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.7/YCS-Windows-Evidence-1.0.0-dev.7.zip) | 67097168 | `5924ef54f126c9bf4b9f4c255430bb502a75b7e44a7c6403ccb1cc05ecf8a51c` |

Os digests acima foram consultados na API GitHub Releases após a publicação; não houve download e re-hash dos binários neste Linux. `SHA256SUMS.txt` e `WINDOWS-BUILD-MANIFEST.json` foram gerados no runner Windows. O ZIP de evidências é criado depois desse manifesto: seu digest é registrado separadamente na tabela. Os downloads exigem acesso ao repositório privado.

Para regenerar, restaure `ycs-daw/source.zip` com `apply-overrides.py` no commit da aplicação e execute o workflow Windows existente. O arquivo histórico e os overrides têm checksums verificados. O pacote não inclui corpus/modelos pessoais, não treina Composer DNA e mantém ACE-Step desativado. O limite de sessão permanece em 24 faixas.
