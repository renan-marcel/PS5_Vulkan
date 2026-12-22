# Sonda Rust do PS5_Vulkan

O PR A exercita uma ABI C de inteiros. O título RADV de controle permanece em C.
O workspace não usa Mesa, SDK Rust, alocador, driver ou chamadas da GPU.

No PowerShell, na raiz do clone, execute `./tools/rust-test.ps1` com Docker Desktop
Linux x86-64. Mantenha PS5_Mesa e PS5_PayloadSDK ao lado de PS5_Vulkan, com
histórico Git e a tag v1.1.0. O invólucro lê a versão Rust, confere as revisões,
constrói a imagem e monta os três clones somente para leitura.

Os resultados ficam em `../output/vulkan-rust/<sha>/native/<host|release>/<UTC>/`.
A variante host inclui testes de unidade e o executável C ligado à biblioteca
otimizada. Release contém a biblioteca FreeBSD. Consulte `reports/manifest.txt`,
`reports/VKR-*.txt` e `logs/link.map`. No Linux, dentro de cada execução,
use `sha256sum -c SHA256SUMS`. O Cargo reutiliza `cargo-target/<sha>/<variante>`.

## Contrato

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
