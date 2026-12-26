# Vulkan com Rust no PS5

A [versão 1.0.0](RUST_PROGRESS.md) compara uma biblioteca Rust `no_std` e
um controle C++ usando o mesmo driver. Veja o [manifesto](RUST_1_0_0_MANIFEST.json)
para conferir revisões, hashes e tempos em nanossegundos. A versão 1.0.0
identifica o consumidor. RADV anuncia Vulkan 1.4 e ps5vk anuncia 1.1.

## Título somente em Rust

Os modos `radv-present-rust`, `ps5vk-present-rust`, `radv-stress-rust` e
`ps5vk-stress-rust` de `tools/rust-radv.sh` compilam o teste de apresentação com
todas as chamadas Vulkan em Rust. O C++ do título só fornece log, relógio e
ponto de entrada. Veja o [desenho e as regras de memória](RUST_ONLY_VULKAN.md)
e os [resultados](RUST_PROGRESS.md#2026-12-24--vulkan-somente-em-rust).

## Benchmarks gráficos

Veja a [bateria de carga](GRAPHICS_BENCHMARKS.md) para executar os testes
de desenho, geometria, transparência e cálculo por fragmento. Consulte os
[resultados por perfil](GRAPHICS_RESULTS.csv) e o [registro de hardware](RUST_PROGRESS.md).

## Executar no Linux sem console

Use Linux x86-64 com Git, Bash, Rust 1.91.1, Clippy, rustfmt, Clang e LLVM 19,
loader Vulkan, lavapipe e os headers da revisão Mesa indicada abaixo.
Execute a partir da raiz do clone com um diretório de saída novo. O script
exporta o HEAD versionado. Para reproduzir a versão publicada no manifesto,
use uma árvore separada na revisão `b56cb09`.

```bash
rustup target add --toolchain 1.91.1 x86_64-unknown-freebsd
git worktree add --detach ../vkr-1.0.0 b56cb09
git clone https://github.com/renan-marcel/PS5_Mesa.git ../vkr-mesa
git -C ../vkr-mesa checkout --detach 1ba9874f478657ccf6da72ce55f0260164cc0bd0
cd ../vkr-1.0.0
bash tools/rust-consumer.sh /tmp/vkr-kit "$PWD/../vkr-mesa/include"
(cd /tmp/vkr-kit/build && sha256sum -c SHA256SUMS)
```

Confira `build/query.log` e `build/transfer.log` no diretório de saída.
Ambos devem terminar com `result=OK`. O [template](../../rust/template/README.md)
explica como recompilar o pacote `consumer.tar.gz` fora do repositório.
Se faltar um ICD, confira a instalação do lavapipe em `/usr/share/vulkan/icd.d`.

## Coletar uma bateria no PS5

Consulte a [preparação do console](../DEPLOYMENT.md) e os
[modos de compilação](RUST_REFERENCE.md#reprodução). Na versão final,
use a mesma revisão `b56cb09` nos quatro títulos. Para a coleta com
`--wait`, use as ferramentas atuais da main, fora da árvore de reprodução.
Depois de confirmar que o runner iniciou e renovou o log, execute
`python tools/rust_batch.py DIRETORIO_DO_BUILD --wait 60` para PPSA99040
ou PPSA99041. Sem a opção, a coleta continua imediata.

A espera consulta apenas `rust-radv.txt` até a entrada no loop de serviço.
Se o prazo expirar, confira a última etapa no arquivo salvo antes de repetir
a coleta. O prazo cobre a espera entre consultas. A transferência FTP tem
seus próprios limites. Um relatório antigo da mesma revisão pode ter os
mesmos identificadores. Confirme a nova execução antes de coletar.

O resultado esperado é `256 cases verified` por driver. Veja os
[casos](RUST_VULKAN_RUNNER_256.md), o [método de medição](RUST_REFERENCE.md)
e os [resultados finais](RUST_PROGRESS.md). O preenchimento do ps5vk ocorre
na CPU durante a submissão. Para avaliar uma otimização, compare mediana
e p95 do mesmo caminho e driver, mantendo a fila e os hashes das leituras.

## Comparar as medições

Com o coletor a partir de 7db2537 e o manifesto 1.0.0 no repositório,
uma coleta completa de PPSA99040 ou PPSA99041 também gera `comparison.md`
e `comparison.json`. O relatório compara o mesmo título com a base. Para
reproduzi-lo a partir de um log existente na raiz do clone, execute

```bash
python3 tools/rust_metrics.py vulkan-init.txt --baseline docs/rust/RUST_1_0_0_MANIFEST.json
```

O delta é a variação percentual em relação à base. Uma fase ausente na base
ou com denominador zero recebe um traço. Confira as revisões e o driver antes
de atribuir uma variação a uma alteração de código. O nome `allocated` no
log representa a capacidade das duas alocações por caminho, inclusive quando
reutilizadas. A partir de 97edfd3, os tempos cobrem preparação dos buffers,
comandos e fence, submissão, espera, mapeamento, verificação e limpeza por
amostra. `residual` cobre o intervalo entre a submissão e o início da espera.
`other` agrega tudo fora de submissão e espera. Veja as
[medições e limites](RUST_PROGRESS.md#2026-12-23--reutilização-de-recursos-e-escolha-de-resolução).

## Validar uma nova versão do SDK

1. Preserve o manifesto anterior. O SDK C do teste e a verificação do SDK Rust
   usam a tag `v1.7.2` (`fc91ce9`). Registre o hash, o Mesa e o compilador.
2. Em árvore isolada, confira os pins de `tools/rust-test.sh` e
   `tools/rust-radv.sh` e recompile as dependências que usam o SDK.
   Verifique a ligação e a inspeção FSELF antes da execução.
3. Repita as dez rodadas de host com `bash tools/rust-regression.sh NOVA_SAIDA`
   no ambiente da [referência](RUST_REFERENCE.md#reprodução). Compare os
   resultados dos quatro títulos, preservando a distinção entre modos de vídeo.
   Gere outro manifesto antes de declarar compatibilidade.

## Histórico da primeira prova de ABI

O PR A exercita uma ABI C de inteiros. O título RADV de controle permanece em C.
Essa prova isolada não usa Mesa, SDK Rust, alocador, driver ou chamadas da GPU.

No PowerShell, na raiz do clone, execute `./tools/rust-test.ps1` com Docker Desktop
Linux x86-64. Mantenha PS5_Mesa e PS5_PayloadSDK ao lado de PS5_Vulkan, com
histórico Git e a tag v1.7.2. O invólucro lê a versão Rust, confere as revisões,
constrói a imagem e monta os três clones somente para leitura.

Os resultados ficam em `../output/vulkan-rust/<sha>/native/<host|release>/<UTC>/`.
A variante host inclui testes de unidade e o executável C ligado à biblioteca
otimizada. Release contém a biblioteca FreeBSD. Consulte `reports/manifest.txt`,
`reports/VKR-*.txt` e `logs/link.map`. No Linux, dentro de cada execução,
use `sha256sum -c SHA256SUMS`. O Cargo reutiliza `cargo-target/<sha>/<variante>`.

### Contrato inicial

O [cabeçalho C](../../rust/bridge/probe.h) declara duas funções.
`ps5vk_rust_probe` soma um módulo 2³². `ps5vk_rust_callback` exige um ponteiro
válido e não nulo para uma função C que retorna normalmente. A chamada é síncrona,
ocorre uma vez e repassa o valor de retorno sem transformação. A biblioteca
não retém ponteiros. Não atravesse a fronteira com exceções ou longjmp.

A staticlib usa core, panic abort e uma instrução de trap em x86-64 em caso
de pânico. Somente o harness de testes usa o runtime de testes do host.
A ligação ao CRT do título fica fora desta etapa. Nenhuma capacidade Vulkan
é anunciada por esses testes.

Consulte [CI](CI.md) e [progresso](RUST_PROGRESS.md).
