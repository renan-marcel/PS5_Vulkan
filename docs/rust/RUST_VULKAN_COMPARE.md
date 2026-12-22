# PS5 Vulkan Rust Compare

O título PPSA99031, código 499fe39, amplia o [teste de transferência](RUST_VULKAN_FILL.md).
O título anterior continua disponível pelo modo -RustFill.

## Reprodução

Execute na raiz do repositório em PowerShell com Docker Desktop Linux x86-64.

```powershell
./tools/rust-radv.ps1 -RustCompare -RadvArtifacts ../output/vulkan-rust/7ee1ab0/radv/debug/20261222-042707/artifacts
```

## Critérios de leitura

O título usa a fila gráfica para quatro submissões sequenciais, duas por
tamanho. C++ e Rust tomam as decisões de alocação, sincronização e limpeza
separadamente. Os dois usam o mesmo adaptador de chamadas Vulkan e o mesmo
dispositivo. Uma falha comum nesse adaptador pode afetar os dois caminhos.

- VKR-031–035. Os buffers de origem têm 4 e 4096 bytes. Os destinos têm
  8 e 4100 bytes para acomodar o deslocamento de 4 bytes. A entrada Rust
  aceita apenas os dois tamanhos previstos e rejeita os demais antes da FFI
  com o adaptador.
- VKR-036–040. C++ verifica o padrão 0xa55ac33c e conserva uma cópia dos
  dados lidos em memória da CPU. Rust compara a sua própria leitura com
  essa referência palavra por palavra. Os quatro bytes iniciais do destino
  ficam fora da comparação.
- VKR-041–045. Cada caminho cria sua própria fence e espera até cinco segundos.
  Um erro na espera interrompe o teste e conserva os objetos até o fim do
  processo. O monitor exige as duas linhas de comparação com match=1 e
  result=OK no final de vulkan-init.txt.

O host simula 20 falhas em cada caminho e testa também referência divergente,
tamanho inválido e falha de limpeza. O alvo contém ps5vk_compare no ELF.
SHA-256 do eboot.bin
`f420d8c47ae768abb534a9f51933aafcfcf26e366eb3a206e8b9a6d6181bd6ce`.

Evidências em C:/Dev/output/vulkan-rust/499fe39, subdiretórios
native/host/20261222-062946, native/release/20261222-062948 e
radv/debug/20261222-062946. O arquivo EVIDENCE.sha256 deste último
diretório cobre os logs e relatórios.

PS5 OK em 2026-12-22. PPSA99031, PID 160. Os 571 arquivos coincidiram
na releitura por FTP. O log registrou match=1 para 4 e 4096 bytes,
quatro submissões e quatro esperas com sucesso, quatro ciclos de limpeza
e result=OK. A interface em CPU chegou ao laço após o primeiro flip.
O teste cobre memória coerente. Os limites inválidos e o timeout foram
simulados no host. Não há conclusão de conformidade Vulkan.
