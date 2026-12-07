# YCS DAW · ferramentas de edição MIDI

**Procurando a DAW desktop completa?** Baixe o [instalador para Windows x64 ou a edição portátil](https://github.com/walteryanko/walteryanko/releases/tag/ycs-daw-desktop-v1.0.0-dev.9) e acesse o [código completo da estação de áudio](https://github.com/walteryanko/walteryanko/tree/ycs-daw-desktop). O restante desta página descreve o editor MIDI para navegador.

Código de edição extraído da YCS Music DAW dev.9: padrões com swing, probabilidade e subdivisão, inversões de acordes, quantização, transposição e edição de eventos na timeline. O painel de padrões e acordes vem do aplicativo original. Esta edição reúne esse painel, o motor de edição e uma interface de execução offline.

**Abrir o programa:** baixe o ZIP, extraia a pasta e abra **Abrir-YCS-DAW.html** em um navegador atual. Não precisa instalar Node nem se conectar à internet. Abra “Patterns e acordes”, selecione os passos, prepare o padrão e insira as notas. Use “Ouvir” ou “Baixar MIDI”. Você pode combinar percussão e acordes, posicionar o cursor e desfazer a última inserção.

**Para contribuir:** o componente original está em `src/PatternComposer.tsx`; a integração para uso offline, em `src/offline.tsx`. Com Node 24, rode `npm ci` e `npm run build` para recriar o HTML. As licenças de React, React DOM e Scheduler acompanham o pacote em `avisos/`.

**Alternativa por linha de comando**, com Node.js 24:
```sh
node sequencer.mjs exemplo.mid x...x... ..x...x. x.x.x.x.
node --test test.mjs
```
Cada argumento é uma linha de percussão; cada posição vale uma semicolcheia. Use até quatro linhas (bumbo, caixa, chimbal fechado e aberto). O arquivo é gravado a 120 BPM sem sobrescrever arquivos existentes. O pacote é uma edição do motor MIDI, não o instalador da estação de áudio completa, e funciona sem conta ou chave de API.

[Baixar ZIP](../../downloads/ycs-daw.zip?raw=true) · [Como contribuir](../)
