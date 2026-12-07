# PCM Score · composição simbólica

O núcleo original do PCM Score dev2 organiza notas, vozes e compassos de uma composição e registra o plano que orientou suas escolhas. Nesta edição, o programa trabalha de forma independente: não precisa de gravações, perfil pessoal, API nem corpus de partituras.

Com Python 3.10+:
```sh
python gerar.py partitura.json --compassos 8 --modo DORIAN --semente 42
python -m unittest -v
```
O JSON inclui a partitura estruturada, o plano e as verificações do próprio motor. Não é uma gravação nem uma partitura diagramada. Repita a semente para comparar decisões; escolha um arquivo de saída novo a cada execução. A função opcional de análise com music21 é independente desse fluxo.

[Baixar ZIP](../../downloads/pcm-score.zip?raw=true) · [Como contribuir](../)
