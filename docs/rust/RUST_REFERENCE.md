# Vulkan Rust 1.0.0-rc.1 no PS5

O [manifesto](RUST_REFERENCE_MANIFEST.json) identifica os binários, fontes,
drivers, relatórios e medições. A revisão padrão é 1e0e9ea. Os títulos
99042 e 99043 foram medidos em 3b6f8b9. A biblioteca Rust do consumidor
teve o mesmo SHA-256 nos cinco títulos e na compilação externa.

## VKR-106–120 · Consumidor e custo da transferência

O [template](../../rust/template/README.md) expõe a biblioteca no_std pela ABI C.
O controle dos exemplos é C++. Três exportações da mesma revisão produziram
o mesmo arquivo de fontes. Em Docker sem rede e sem o repositório montado,
a ausência dos headers gerou diagnóstico. Com os headers explícitos, os
binários coincidiram e os exemplos de consulta e transferência passaram
dez vezes cada no lavapipe. O pacote inclui a licença e os avisos.
SDK e drivers são dependências externas.

| Driver | Caminho | Mediana total (µs) | p95 (µs) | Dois buffers (bytes) |
| --- | --- | ---: | ---: | ---: |
| ps5vk | C++ | 73,129 | 86,761 | 8448 |
| ps5vk | Rust | 73,009 | 84,997 | 8448 |
| RADV debug | C++ | 130,622 | 142,810 | 8208 |
| RADV debug | Rust | 130,622 | 150,989 | 8208 |

Em cada par, C++ precedeu Rust. O primeiro par foi separado, sem controle
de cache frio. Após cinco pares de aquecimento, foram medidos 100 pares
com 4096 bytes por transferência e limite de 5 s por fence. O p95 usa
o posto mais próximo. O relógio monotônico cobre alocação, submissão,
espera, leitura, verificação e liberação, excluindo o log. O campo
`other` subtrai submissão e espera do total. A memória contabiliza as
alocações dos buffers, sem medir RSS. O ps5vk executa o preenchimento
na CPU durante a submissão. Os tempos não isolam o custo da GPU.

## VKR-121–130 · Falhas e repetição

Dez rodadas no host passaram com formatação, Clippy, testes de ABI,
consultas, inicialização, callbacks ausentes, duplicados ou incorretos,
20 falhas injetadas por caminho de transferência e divergência de bytes.
Os testes de imagem e apresentação cobriram também timeout, out-of-date
e suboptimal. Por rodada, lavapipe passou 256 casos, 384 leituras e
600 quadros com 1800 amostras e uma recriação. Rustdoc gerou três crates.

A CI nativa passou com 3 testes GTest e 51 de integração, com uma omissão
por falta do patch opcional. A inspeção FSELF teve zero erros. Passaram
as auditorias de comandos, formatos e limites (97 de 106 cobertos),
a ligação de PSBC e runtime, cinco títulos nativos, 206 registros PASS
do runner e 185 do driver. O teste de cache confirmou reutilização,
invalidação ao mudar ps_iter_samples e recuperação de cache corrompido.

## VKR-131–135 · Aplicação de referência

**Apresentação do ps5vk — OK em 4K.** Para esta candidata, os 600 quadros
do PPSA99044 em 3840×2160 atendem ao critério de apresentação. A recusa
de 1080p no PPSA99043 fica registrada como limitação sem bloquear a aceitação.

| Título | Driver | Resultado no PS5 |
| --- | --- | --- |
| PPSA99041 | ps5vk | 256/256, PID 124 |
| PPSA99040 | RADV debug | 256/256, PID 125 |
| PPSA99042 | RADV debug | 1920×1080, 600 quadros em 10040 ms |
| PPSA99043 | ps5vk | FAIL, 1920×1080 recusado antes do primeiro quadro |
| PPSA99044 | ps5vk | 3840×2160, 600 quadros em 9991 ms |

Cada bateria teve 64 casos de buffer, 64 de compute e 32 de cada grupo
clear, triangle, indexed e texture. Foram 512 submissões e esperas por
bateria, fora as 212 transferências de medição. Nenhum caso foi pulado.
As 384 leituras por driver (6291456 bytes) coincidiram com o oráculo Python
e o lavapipe. A concatenação por nome ordenado teve SHA-256
`1a2959d652a34c2088ae9c2642ff24104925edbcb0e94d00a4e2540cc0db4bc3`,
igual ao de duas execuções anteriores por driver em f3a99e1.

As duas apresentações completas usaram FIFO a 59,940 Hz, três imagens por
swapchain, uma recriação após 300 quadros e 1800 amostras corretas.
No teste 99043, o ps5vk anunciou apenas 3840×2160. O adaptador devolveu
VK_ERROR_FORMAT_NOT_SUPPORTED (-11). A limpeza terminou nos três testes.

## Reprodução

Use uma árvore limpa em 1e0e9ea, Rust 1.91.1, LLVM/Clang 19, alvo
x86_64-unknown-freebsd, glslang e lavapipe. Use as revisões do manifesto
para os headers Mesa e o SDK do driver. Substitua /driver e /radv pelas
raízes já compiladas do ps5vk com runtime e PSBC e do RADV debug.

```sh
bash tools/rust-consumer.sh /tmp/new-kit /work/PS5_Mesa/include
bash tools/rust-regression.sh /tmp/new-regression
bash tools/rust-radv.sh /driver ps5vk-reference
bash tools/rust-radv.sh /radv radv-reference
bash tools/rust-radv.sh /driver ps5vk-present-4k
```

Em 3b6f8b9 use os modos radv-present e ps5vk-present para os ensaios
1080p. Com o título instalado, use `python tools/rust_batch.py DIRETORIO_DO_BUILD`
para coletar a bateria e `python tools/rust_metrics.py vulkan-init.txt`
para conferir a sequência e obter tempos em nanossegundos. A exportação
grava HEAD em REVISION, portanto outra revisão altera o hash do pacote.
