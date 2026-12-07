> Registro histórico das etapas anteriores. Para a continuação dev.8 de 2026-10-16, veja [WORKFLOW_DEV8.md](WORKFLOW_DEV8.md) e o inventário estático Cubase.

# REA e auditoria da referência

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

Pasta localizada: https://drive.google.com/drive/folders/1bOmayvI7HZhXsDgSr6p3sheORKEe9Prn

Inventário direto observado: Setup, Crack, How to Install.txt (810 bytes), AppDoze.net.txt (40 bytes). Setup contém PFiles64, CFiles64, Appdata, CommApp e Fonts. O inventário de metadados indica um pacote de terceiro; não comprova licença ou integridade. Não foram executados instaladores/cracks, nem descompilados ou reutilizados binários, modelos ou gráficos Steinberg. Hashes e assinaturas dos executáveis Cubase permanecem não verificados. A execução desse pacote não foi usada como referência de comportamento.

REA: https://github.com/morluto/rea
Comando efetivamente executado: `npx -y rea-agents@latest analyze-javascript-application <YCS/dist> --json`.
Resultado: falha `capability_unavailable / unsupported_provider`. O provedor process-ownership exigiu `ps -axo pid=,ppid=,pgid=,uid=,stat=,command=`, que retornou `fatal library error, lookup self`. A ferramenta produziu inventário parcial, não análise funcional concluída. Não se contornou esse controle.

A investigação útil prosseguiu pela fonte própria: cancelamento de pointer chamava o commit; atalhos estavam dispersos; o pacote dev.3 omitia o modelo HTDemucs apesar de expor o painel. Os três achados produziram mudanças de código e gates de regressão. A análise YCS por fonte é de alta confiança para esses caminhos; a equivalência perceptiva/operacional com Cubase é não verificada.

## Inventário complementar de metadados

Em `Setup/PFiles64/Steinberg/Cubase 15`, a listagem acessível devolveu: Components, Externals, Help, Fonts, VST3, VST XMLs, Presets, Project Templates, midiremote_factory_scripts, Html, Click Samples, VST Sound, Skins, Scripts, Startup, Track Pictures e midi port enabler. Os demais ramos expõem Steinberg e SMuFL. Trata-se de inventário parcial de diretórios, sem inspeção do conteúdo proprietário.

Nenhum executável foi devolvido por essas consultas de filhos; isso não prova ausência no pacote. Sem acesso aos bytes e à cadeia de assinatura, não foi possível confirmar versão PE 15.0.5, SHA256/Authenticode, origem oficial ou licença. Nomes de pasta não substituem essas verificações.
