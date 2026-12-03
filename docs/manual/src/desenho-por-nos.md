# Desenho por nós (esteiras e corredores)

No UTSim 3D, esteiras e corredores de pedestres se desenham como ruas num mapa: cada clique
no chão põe um **nó**, e entre dois nós fica um **trecho**. Este capítulo reúne o que a
ferramenta faz. O formato das esteiras desenhadas (`route`, nós, raios, acionamento) e a
conta da velocidade estão em [Esteiras e porta-paletes](esteiras-e-porta-paletes.md). Os
corredores, a rede que sai deles e a regra dos cruzamentos estão em
[Corredores e faixas de segurança](corredores.md).

## As ferramentas

No Editar, o grupo Mover da Biblioteca de objetos tem três ferramentas de desenho:

- **Esteira desenhada**: esteira simples, a 0,8 m do chão.
- **Esteira com canaletas**: a mesma esteira, com as canaletas laterais.
- **Corredor desenhado**: corredor de pedestres no piso, com rampas e curvas. Ele aparece na
  Árvore do modelo junto com os corredores feitos com a ferramenta Corredor.

O botão **Trajeto** da faixa de ferramentas, entre Corredor e Zona, arma de novo a última
dessas três que foi usada (no começo, a Esteira desenhada). A tecla **T** faz o mesmo e,
apertada outra vez, volta ao Selecionar.

## Desenhar

- **Pôr nós:** um clique no chão por nó. **Enter** termina, **Backspace** volta um nó e
  **Esc** cancela. Com o cursor apontando a direção, digite o comprimento do trecho (por
  exemplo `3,5`) e tecle Enter: o nó vai a exatamente essa distância.
- **Altura:** PageUp e PageDown sobem e descem o próximo nó 10 cm (Shift: 1 cm). No painel,
  "Inclinação fixa no próximo trecho" dá a altura de cada nó pela inclinação em %.
- **Leitura:** perto do cursor aparecem o comprimento e a inclinação do trecho e o total. A
  leitura fica vermelha quando passa da inclinação máxima ou quando a curva fica mais
  fechada que o raio mínimo.

### O encaixe

O próximo nó encaixa no que estiver perto, nesta ordem: uma porta (a ponta de uma esteira, a
face ou o centro de um objeto), um nó de outro trajeto, a linha de outra esteira ou de um
corredor, a direção do trecho anterior (até 6° dela), um ângulo de 15 em 15° a partir do nó
anterior e, por fim, a grade.

Um marcador no cursor mostra o encaixe antes do clique:

| Marcador | Encaixe |
|---|---|
| Quadrado | Porta |
| Losango | Nó de outro trajeto |
| T | Linha de outra esteira (junção ou desvio em T) |
| Traço, com linha tracejada | Direção do trecho anterior ou passo de 15° |
| Cruz | Grade |

- **Guias de alinhamento:** na grade, um nó a menos de 15 cm do X ou do Y de um nó já posto
  se alinha com ele. Linhas tracejadas mostram o alinhamento, e a barra de estado diz
  "alinhado com um nó".
- **Alt ao clicar:** põe o nó onde está o mouse, sem encaixe nenhum.

### Curvas

O raio de desenho das curvas começa no **raio mínimo** do tipo: 0,8 m na esteira e 0,5 m no
corredor desenhado. Com raio 0, o nó fica uma quina viva. `[` e `]` mudam o raio da próxima
curva, e o painel tem o campo "Raio das curvas".

A curva nunca passa da metade de nenhum dos dois trechos. Com trechos curtos, o raio usado
fica menor que o pedido. O painel do trajeto avisa os nós onde a curva ficou mais fechada
que o mínimo, a quina viva incluída. O botão **Arredondar as quinas** põe em cada nó do meio
o maior raio que cabe, até o raio de desenho (no mínimo o do tipo). Uma curva que já é mais
aberta não muda.

## Editar

- **Selecionar:** um clique num nó o seleciona, e Shift + clique soma nós do mesmo trajeto.
  Arraste o losango no chão para mover o nó (com Ctrl, só num eixo) e o topo da haste para
  mudar a altura.
- **Nós ligados andam juntos:** a ponta de uma esteira e o começo da seguinte, no mesmo
  lugar, são um nó só para quem arrasta. Arrastar um deles leva os outros, num só passo de
  desfazer. Vale também para as metades de uma esteira dividida e para as pontas de
  corredores no mesmo lugar. Com **Alt** ao arrastar, o nó se solta delas.
- **Trecho:** um clique no losango laranja do meio de um trecho, ou dois nós vizinhos (um
  clique e Shift + clique), seleciona o trecho. **Del** com o trecho selecionado pergunta se
  apaga o trecho, só os dois nós ou nada.
- **Comprimento do trecho:** com o trecho selecionado, o painel mostra "Comprimento do trecho
  (m)", de nó a nó. Um valor novo leva o nó de depois na direção do trecho, com a mesma
  inclinação. Os nós seguintes e as pontas ligadas vão junto.
- **Velocidade:** o painel da esteira tem o campo "Velocidade (m/s)", o mesmo das
  Propriedades. Com um trecho selecionado, ele mostra o tempo de passagem pelo trecho e
  "Velocidade deste trecho (m/s)". Uma velocidade diferente divide a esteira nas pontas do
  trecho, e o pedaço fica com ela. O modelo tem uma velocidade por esteira, então cada
  pedaço é uma esteira, ligada em série às vizinhas.
- **Curvar, mover e girar:** arraste o losango laranja do meio de um trecho para curvá-lo.
  Arraste o quadrado verde no meio do trajeto para movê-lo inteiro, e o anel laranja ao lado
  dele para girá-lo.

## Desvios e junções

Uma esteira que **começa** num ponto de outra é um **desvio**: a outra é dividida ali, e a
primeira metade passa a entregar para a segunda e para a nova. Uma esteira que **acaba**
num ponto de outra é uma **junção**: a outra é dividida ali, e a nova entra na segunda
metade.

- **Na linha:** clique na linha de outra esteira, longe das pontas (marcador T).
- **Num nó do meio:** clique num nó do meio de outra esteira e clique de novo nele. A outra é
  dividida nesse nó, sem nó novo por cima.

O painel da esteira que se divide mostra a seção **Desvio**, com a **Regra do desvio**. É a
regra de saída das Propriedades: primeira livre, rodízio, aleatória ou pesos (veja
[Conexões e regras de saída](conexoes.md)). Com pesos, há um campo por saída, com a parte de
cada uma em %. Na vista, um losango marca o nó de desvio, com a regra ou as % por cima. Outro
losango marca a junção, e o painel dela avisa que as peças entram na ordem em que chegam.

Tudo o que se faz com a ferramenta se desfaz com Ctrl+Z.
