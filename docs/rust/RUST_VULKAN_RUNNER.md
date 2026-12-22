# PS5 Vulkan Rust Runner

O PPSA99032 executa até 32 casos por abertura. O código do título é
79adecd. Os controles anteriores continuam instalados separadamente.
A cena de diagnóstico usa a CPU. A GPU desenha as imagens fora da tela.

## Fluxo

Na raiz do repositório com Docker Desktop Linux x86-64, use PowerShell.
O comando de build usa o HEAD local e não transfere arquivos ao console.

```powershell
./tools/rust-radv.ps1 -RustBatch -RadvArtifacts ../output/vulkan-rust/7ee1ab0/radv/debug/20261222-042707/artifacts
```

Para usar o título já instalado, defina PS5_HOST no ambiente ou em .env
e use o diretório da compilação instalada. Com o aplicativo fechado,
o exemplo abaixo troca somente a fila e preserva a anterior na pasta
de evidências. Não requer recompilar o executável.

```powershell
$build = '../output/vulkan-rust/79adecd/radv/debug/20261222-063754'
python tools/rust_batch.py $build --queue rust/bridge/queue.txt
```

Abra PS5 Vulkan Rust Runner uma vez. O monitor opcional
`python tools/radv_monitor.py --seconds 180` acompanha o andamento.
A tela mostra PASS, FAIL e SKIP após a bateria. Para recolher os dados,
aguarde o resumo e execute `python tools/rust_batch.py $build`.
O coletor cria um diretório datado ao lado do build. Ele compara revisão,
fila, eventos, resultado final e todos os pixels das duas leituras com
uma referência calculada na estação. Uma nova abertura com a mesma fila
sobrescreve os logs do título. Colete antes de reabrir e confira o PID
para distinguir execuções idênticas.

Para atualizar um runner já instalado e fechado, a opção explícita
`--update` compara os arquivos do pacote com os do console, envia apenas
as diferenças e relê cada alteração. Preserva a fila personalizada.
Não instala uma árvore nova e não remove arquivos antigos.

## Fila

Arquivo rust-queue.txt em ASCII, no máximo 2048 bytes. Uma linha por caso,
com um espaço entre comando e argumento. Linhas vazias são ignoradas.
Um erro rejeita a fila inteira antes de executar os casos.

```text
buffer 4
buffer 1048576
clear 123456ff
triangle 0000ffff
```

- `buffer` aceita de 4 a 1048576 bytes em múltiplos de quatro. O destino
  recebe a cópia no offset 4, como no [controle anterior](RUST_VULKAN_COMPARE.md).
- `clear` aceita oito dígitos hexadecimais RRGGBBAA.
- `triangle` usa a mesma sintaxe para o fundo. O vermelho opaco é recusado
  porque ocultaria o triângulo. Os shaders smoke.vert e smoke.frag do
  RADV são compilados para Vulkan 1.0 com glslang 15.2.0. Os hashes ficam
  em reports/shaders.sha256.
- Para repetir apenas um subconjunto, envie uma fila contendo suas linhas.
  As posições são renumeradas na ordem da nova fila.

## Evidência e limites

A inicialização, o contrato FFI e as consultas são pré-requisitos comuns.
A fila não inclui testes AGC. O Rust valida a fila, conduz a execução
pelos callbacks e compara os dados. O adaptador C++ cria os objetos Vulkan,
grava comandos e libera recursos. C++ executa primeiro e grava a referência
antes da segunda submissão. Os dois caminhos compartilham o adaptador.
Os relatórios são vulkan-init.txt e rust-cases.jsonl. O último RUN sem
conclusão identifica uma interrupção. Falhas de comparação permitem
continuar. Uma espera inconclusiva gera PENDING e SKIP nos casos seguintes
e retém o dispositivo até o fim do processo.

Para RGBA8 UNORM 64 × 64, o runner consulta suporte à combinação de uso
como anexo de cor e fonte de transferência. A cópia usa linhas consecutivas
de 256 bytes, sem padding, com origem no canto superior esquerdo.
A comparação é exata nos quatro canais. O triângulo é vermelho quando
2x + y ≤ 62 para índices inteiros começando em zero. Nenhum centro de
pixel fica sobre a diagonal. Os arquivos case-NN-cpp.rgba e case-NN-rust.rgba
têm 16384 bytes cada. O log usa FNV-1a e a coleta calcula SHA-256.

O Docker validou os dez casos em lavapipe antes da ligação para PS5.
O diretório do build separa reports/host-batch dos relatórios do console.
A memória de leitura deve ser visível e coerente. Os resultados não
estabelecem conformidade Vulkan.

## Resultados de 2026-12-22

PS5 OK, PPSA99032, PID 167. O build 79adecd executou dez casos em uma
abertura, com 20 submissões e 20 esperas concluídas. VKR-031–045 teve
cinco tamanhos de buffer, VKR-046–055 teve três limpezas e VKR-056–060
teve dois triângulos. Nenhuma falha ou caso ignorado. As dez leituras
RGBA do PS5 coincidiram byte a byte com as do lavapipe e com a referência
calculada na estação. A interface chegou ao laço após o primeiro flip.
Os 572 arquivos enviados coincidiram na releitura após uma reconexão.

Evidências em C:/Dev/output/vulkan-rust/79adecd/radv/debug/20261222-063754.
Consulte reports/ps5-batch, reports/ps5debug.json, logs/ps5-check.log e
EVIDENCE.sha256. SHA-256 de eboot.bin
`c6747d5013fc6e70e02e193a534a7c2d278b2cac9d347f63b87cbfbea1a5f5b9`.

## Bateria ampliada

Para executar 18 buffers, dez limpezas e quatro triângulos, use a opção
`--queue rust/bridge/queue-32.txt` com o aplicativo fechado. Os tamanhos
incluem os limites de 64, 256, 4096 e 65536 bytes e seus vizinhos alinhados.
A bateria de 32 passou no lavapipe, em
C:/Dev/output/vulkan-rust/79adecd/radv/host/20261222-064146. A confirmação
no PS5 ainda está pendente. A troca de fila e a atualização incremental
foram testadas com FTP simulado. A coleta foi exercitada no console.
