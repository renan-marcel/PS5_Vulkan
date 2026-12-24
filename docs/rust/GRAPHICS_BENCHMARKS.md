# Benchmarks gráficos no PS5

Os modos opcionais `radv-stress` (PPSA99042) e `ps5vk-stress` (PPSA99044)
usam os títulos de apresentação já existentes. O binário de carga substitui
temporariamente o executável de apresentação no mesmo título. Preserve o
build anterior para restaurá-lo ao terminar. A bateria normal de 600 quadros
continua disponível em `radv-present` e `ps5vk-present-4k`.

## Cargas

Cada rodada usa 600 quadros e recria a swapchain antes do quadro 300.
As três primeiras repetem os perfis abaixo, 50 quadros por perfil, na
ordem indicada. A quarta mantém a carga combinada por 600 quadros.
A quinta aumenta o trabalho do fragment shader em função do tempo observado.

| Perfil | Chamadas por quadro | Triângulos | Camadas | Iterações por fragmento |
| --- | ---: | ---: | ---: | ---: |
| base | 1 | 2 | 1 | 0 |
| calls64 | 64 | 128 | 1 | 0 |
| calls256 | 256 | 512 | 1 | 0 |
| mesh8k | 1 | 8.192 | 1 | 0 |
| mesh128k | 1 | 131.072 | 1 | 0 |
| mesh512k | 1 | 524.288 | 1 | 0 |
| blend4 | 4 | 8 | 4 | 0 |
| blend16 | 16 | 32 | 16 | 0 |
| blend32 | 32 | 64 | 32 | 0 |
| math32 | 1 | 2 | 1 | 32 |
| math128 | 1 | 2 | 1 | 128 |
| mixed | 128 | 65.536 | 8 | 32 |
| adaptive | 128 | 65.536 | 8 | 32 a 1.024 |

A carga adaptativa dobra as iterações a cada 30 quadros. Ela mantém o
nível quando a soma dos intervalos de submissão, apresentação e espera
atinge um segundo na janela, um quadro atinge 80 ms nesses intervalos
ou o nível chega a 1.024 iterações. O limite é um teto do teste.
O nível mantido é o primeiro que atinge um limite, portanto já excede
33,3 ms por quadro quando para pela soma da janela. Para saber qual carga
cabe em um orçamento, consulte `gpu_median_ns` nos níveis anteriores.
A resolução, a frequência, a sincronização e o driver influenciam o ponto
de estabilização. O programa não mede temperatura ou utilização da GPU.

O shader usa uma malha de quadrados gerada a partir do índice do vértice.
As camadas usam mistura alfa. Cada iteração avalia uma recorrência vetorial
com seno que altera a cor final. O canto superior esquerdo, o centro e o
canto inferior direito são verificados após a fence. O centro codifica o
índice global do quadro. São 9.000 verificações pontuais, sem comparação
de todos os pixels da cena. Os três pontos vêm da última camada, opaca
nesses pixels. A verificação não detecta camadas intermediárias ausentes
nem confirma a quantidade de iterações executadas.

## Reproduzir

Use as [dependências da referência](RUST_REFERENCE.md#reprodução) e uma
árvore limpa. Os diretórios de entrada abaixo representam o driver ps5vk
compilado e os artefatos RADV debug, respectivamente.

```bash
bash tools/rust-radv.sh /driver ps5vk-stress
bash tools/rust-radv.sh /radv radv-stress
```

Cada build executa a sequência inteira em lavapipe (320×180) antes de
empacotar o alvo. Consulte `reports/host-present/graphics.csv` e
`logs/host-present.txt`. Para o console, siga a [configuração de
implantação](../DEPLOYMENT.md). Use o diretório do build que contém
`artifacts`, `reports` e `SHA256SUMS`. Com o título instalado e fechado,
execute o primeiro comando. Abra o título e confirme o novo processo
e a renovação do log antes do segundo comando.

```bash
python tools/rust_batch.py DIRETORIO_DO_BUILD --update
python tools/rust_batch.py DIRETORIO_DO_BUILD --wait 615
```

A coleta grava os relatórios em uma nova pasta. Espere a conclusão antes
de fechar o aplicativo. Se o título for interrompido, preserve o log parcial.
Para restaurar a apresentação comum, repita `--update` com o diretório
do build comum e o título fechado. O mesmo ID pode identificar os dois
binários. Confira a revisão e o hash do executável.

Para conferir o log novamente sem console, execute

```bash
python tools/rust_graphics.py vulkan-init.txt --csv graphics.csv > graphics.json
```

## Interpretação

- `fps` divide 600 pelo tempo da rodada em segundos, incluindo a recriação
  da swapchain, gravação do log e sincronização FIFO.
- `fps_average` e `fps_worst` vêm do [contador](FPS_COUNTER.md) mostrado na
  tela. O primeiro usa os 599 intervalos entre apresentações da rodada. O
  segundo é a janela completa de 30 quadros mais lenta. Logs anteriores ao
  contador não têm esses campos.
- `median_ns`, `p95_ns`, `p99_ns` e `max_ns` descrevem a soma dos tempos
  de aquisição, gravação, submissão, apresentação, espera e verificação.
  O relógio monotônico mede intervalos na CPU.
  A soma exclui o tempo entre as chamadas e a recriação da swapchain.
- `gpu_median_ns`, `gpu_p95_ns` e `gpu_max_ns` usam dois timestamps Vulkan
  em torno do render pass, lidos após a fence. Excluem a cópia dos pixels,
  a apresentação e a espera. Use estas colunas para comparar cargas.
  O validador rejeita um intervalo ausente, nulo ou mais de 1% maior que
  a soma de submissão, apresentação e espera do mesmo quadro. Logs
  anteriores a 6b2c45a não têm estas colunas e continuam aceitos.
- RADV e ps5vk consultam a conclusão continuamente por 1,5 ms e depois
  dormem 1 ms entre consultas. Acima desse tempo, os intervalos da CPU
  avançam em degraus de aproximadamente 1,1 ms e podem igualar cargas com
  custos diferentes. Um p95 próximo da mediana não indica precisão.
- `submit_to_wait_median_ns` e `submit_to_wait_p95_ns` usam apenas as três
  etapas da rampa. A aquisição em FIFO pode mascarar o custo de workloads
  leves. Compare o mesmo perfil, resolução e nível de iterações.
- `over_33ms` conta quadros acima de 33 ms na soma das seis etapas.
  Os percentis usam o posto mais próximo. O CSV separa rodadas e níveis.
  Com 50 quadros ou menos, `p99_ns` é igual a `max_ns`.
- A ordem dos perfis é fixa. O perfil `blend4` sempre começa logo após a
  recriação da swapchain, e o quadro 0 de cada rodada inclui a gravação de
  linhas de diagnóstico nos intervalos da CPU.
- A aquisição tem prazo de 2 s e a fence de 5 s. Uma rodada deixa de
  adquirir imagens após 120 s. Esses limites não interrompem chamadas de
  driver bloqueadas. Quando a conclusão da GPU é incerta, o aplicativo
  preserva os recursos pendentes e não inicia a próxima carga.
