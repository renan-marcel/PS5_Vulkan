# PS5 Vulkan Rust Runner 256

PPSA99033, código 110e67e. Executa até 256 casos sequenciais por abertura.
O [runner de 32 casos](RUST_VULKAN_RUNNER.md) mantém seu ID PPSA99032,
sua ABI de fila e o modo -RustBatch. A nova opção é -RustBatch256.

## Bateria padrão

| IDs | Comando | O que é comparado |
| --- | --- | --- |
| 1–64 | buffer | 4 bytes a 1 MiB, incluindo tamanhos próximos de potências de dois. Cópia no offset 4. |
| 65–96 | clear | Cor uniforme RGBA8, 64 × 64. |
| 97–128 | triangle | Triângulo vermelho sobre fundos diferentes, 64 × 64. |
| 129–160 | indexed | Triângulo de cor uniforme sobre preto, 32 × 128. |
| 161–192 | texture | Quatro quadrantes de uma textura 2 × 2 ampliada para 128 × 32 com filtro nearest. |
| 193–256 | compute | De 1 a 64 grupos de 64 invocações, com dois despachos por submissão. |

Cada caso tem uma submissão de controle C++ e outra conduzida por Rust.
O Rust interpreta a fila e compara os resultados da segunda leitura. O
adaptador C++ compartilhado monta estruturas Vulkan, cria pipelines, grava
comandos e libera os recursos. O teste verifica o caminho integrado em
RADV debug. A tela continua em CPU e apresenta o resumo final da bateria.

## Critérios

- VKR-031–060. Regressão de buffers e imagens. As coordenadas usam o
  centro do pixel, sem tolerância de canal. O triângulo satisfaz
  (x + 0,5) / (largura / 2) + (y + 0,5) / altura < 1.
- VKR-061–065. O desenho indexado lê vértices no offset 32 e índices
  de 16 bits no offset 96 em ordem não sequencial. A cor vem de um
  uniforme de 16 bytes no offset 256.
- VKR-066–070. A cópia de uma textura começa no offset 256. Uma barreira
  ordena a escrita por transferência antes da leitura no fragment shader.
  Um descritor combina a imagem e o sampler. Os quadrantes preservam a
  cor base ou invertem um dos canais R, G e B.
- VKR-071–075. O descritor de armazenamento começa no offset 256. O primeiro
  despacho grava 3i + 7. Depois de uma barreira de computação, o segundo
  lê a mesma palavra, aplica XOR com 0x5a39c7e1 e soma i. O restante das
  4096 palavras e as guardas de 256 bytes antes e depois mantêm 0xa5a5a5a5.
  A verificação de guardas ocorre antes da comparação das palavras úteis.

Os arquivos .rgba e .words têm 16384 bytes. O host verifica as leituras
com uma referência Python independente. A fila não inclui casos AGC
marcados como falhos. A espera de cinco segundos permanece por submissão.
Uma falha na espera retém recursos e impede submissões posteriores.
Falhas parciais são exercitadas no host por callbacks simulados.

## Reprodução e seleção

Na raiz do repositório, com Docker Desktop Linux x86-64 e o RADV fixado,
execute em PowerShell.

```powershell
./tools/rust-radv.ps1 -RustBatch256 -RadvArtifacts ../output/vulkan-rust/7ee1ab0/radv/debug/20261222-042707/artifacts
```

O build gera a fila por tools/rust_queue.py, valida os novos shaders com
spirv-val e executa a bateria em lavapipe. O arquivo instalado é
rust-queue.txt. A fila aceita até 8192 bytes ASCII e 256 linhas úteis.
Para repetir só alguns casos, use um arquivo como o seguinte.

```text
buffer 4096
clear 123456ff
triangle 0000ffff
indexed ff8000ff
texture 234567ff
compute 64
```

Use RRGGBBAA. O fundo de triangle não pode ser vermelho opaco e a cor
de indexed não pode ser preto opaco. A entrada compute é decimal de 1 a 64.
A fila inválida é rejeitada por inteiro. Com o runner fechado e PS5_HOST
configurado, envie somente a fila escolhida. Para voltar aos 256 casos,
envie a fila do pacote.

```powershell
$build = '../output/vulkan-rust/110e67e/radv/debug/20261222-064818'
python tools/rust_batch.py $build --queue "$build/artifacts/PPSA99033/rust-queue.txt"
```

Abra o título uma vez. O monitor opcional
`python tools/radv_monitor.py --seconds 180` acompanha o progresso.
Após o resumo, execute `python tools/rust_batch.py $build` para coletar
os resultados em outro diretório datado. O coletor verifica o ID de
build, a ordem e o estado dos casos e compara cada leitura com Python.
Confira o PID para distinguir execuções sucessivas da mesma fila.

## Evidência de 2026-12-22

Build em C:/Dev/output/vulkan-rust/110e67e/radv/debug/20261222-064818.
Host com 256 casos em lavapipe e 384 leituras verificadas. O FSELF teve
zero erros estáticos. SHA-256 de eboot.bin
`610762f5faa1cd65d7d5deb438731fb2751332da3f9cb0b1e70d5ceb5abf4f8d`.

PS5 aprovado. Os 572 arquivos instalados foram conferidos por SHA-256.
O log identifica PPSA99033, build 110e67e, RADV NAVI21 e API 1.4.354.
Os 256 casos passaram sem falhas ou omissões, com 512 submissões e 512
esperas concluídas. As 384 leituras de imagens e computação coincidiram
byte a byte com o lavapipe e com a referência Python. O log confirma
a destruição do dispositivo e da instância e a entrada no laço após o
primeiro flip. O usuário confirmou o resumo na tela. Na coleta, o PS5Debug
já indicava PID 0, sem aplicação em primeiro plano. Não há PID da execução.

Consulte reports/ps5-batch, logs/ps5-check.log e EVIDENCE.sha256 no
diretório do build. A coleta original está na pasta irmã 20261222-065509-682139.
Os resultados cobrem os cenários descritos de VKR-031 a VKR-075.
Falhas parciais e timeout foram simulados no host. A bateria não avalia
conformidade Vulkan.

## Runner ps5vk PPSA99037 — 2026-12-22

Use o ambiente Docker do [teste de transferência](RUST_VULKAN_FILL.md)
com a árvore compilada montada em `/driver` e execute
`bash tools/rust-radv.sh /driver ps5vk-batch256`. O pacote leva somente
os 64 buffers de `reports/buffers.txt` como fila inicial. A fila completa
fica em `reports/host-batch/rust-queue.txt`. O coletor identifica o título
pelo diretório do pacote.

Com `build` apontando para o diretório que contém `artifacts` e `reports`,
execute `python tools/rust_batch.py "$build"` após cada rodada. Confira o
resultado antes de trocar a fila. Com o título fechado, use
`python tools/rust_batch.py "$build" --queue "$build/reports/host-batch/rust-queue.txt"`
para repetir os buffers e incluir os 192 casos de gráficos e computação.
Abra o título novamente e colete os relatórios da nova execução.

Build `f0935e1`, driver da árvore `7d23e36`. O lavapipe passou nos 256
casos com 384 leituras iguais à referência Python. No host, o ICD ps5vk
passou nos 64 buffers com 128 submissões. O FSELF teve zero erros
estáticos. Os hashes dos 572 arquivos lidos por FTP em modo bruto
coincidiram com o manifesto. A listagem final da primeira conexão omitiu
eboot.bin. Uma nova conexão confirmou a presença e o hash do arquivo.
SHA-256 de eboot.bin
`44d7c5bcaaeda8b8482bc2ef12ff1a582733a9bf808e9858a22e2b18d4f19c3f`.

### PS5 com ps5vk — primeira rodada de 64 buffers

O PPSA99037, build `f0935e1`, PID 104, identificou PS5 AGC GPU (ps5vk)
e API 1.1.0. Os 64 casos de 4 bytes a 1 MiB passaram sem falhas ou
omissões. Cada caso completou a submissão C++ e a espera pela fence
antes da submissão Rust e da segunda espera. As 128 submissões e as
128 esperas retornaram VK_SUCCESS. O log confirmou a destruição do
dispositivo e da instância, `result=OK` e o laço após o primeiro flip.

Na coleta `20261222-233918-370334`, o arquivo `rust-cases.jsonl`
coincidiu byte a byte com o do ps5vk no host. Os 64 pares RUN/PASS
também coincidiram com o início das filas do RADV no PS5 e do lavapipe.
SHA-256 do arquivo
`89f85a5ff810a20c29e6b068582157f04ddb3e62a6ef4fa636efa22d370b9d00`.

### PS5 com ps5vk — rodada completa de 2026-12-22

PPSA99037, PID 105, build `f0935e1`, PS5 AGC GPU (ps5vk), API 1.1.0.
A coleta `20261223-014738-789603` (UTC) registrou 256 PASS, 0 FAIL e
0 SKIP. Passaram 64 buffers, 32 clears, 32 triângulos, 32 desenhos
indexados, 32 texturas e 64 casos de computação. As 512 submissões e
512 esperas retornaram VK_SUCCESS. O log confirmou a destruição do
dispositivo e da instância, `result=OK` e o laço após o primeiro flip.

A fila e os 256 pares RUN/PASS coincidiram com o RADV no PS5
(`110e67e`, PPSA99033) e o lavapipe no host (`f0935e1`). Os 256 arquivos
RGBA e 128 arquivos de computação das leituras C++ e Rust totalizaram
6.291.456 bytes. Todos coincidiram byte a byte com os dois controles
e com a referência Python. SHA-256 de `rust-cases.jsonl`
`8b8003422dde4d0adf099d7e05309be7b10f4263f604d750ca7697c5a83d4b51`.

Esta rodada cobre os casos portáveis de VKR-096–100. A comparação de
extensões e recusas está em [VKR-101–105](RUST_EXTENSIONS.md).
