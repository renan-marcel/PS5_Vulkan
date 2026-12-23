# VKR-101–105 — extensões e recusas no PS5

Em 2026-12-23, os dois títulos do build `423209d` enumeraram as extensões
de instância e de dispositivo no console. Na [matriz completa](RUST_EXTENSIONS.csv),
um número indica a revisão anunciada (`specVersion`). Uma célula vazia
indica ausência na enumeração daquela variante. Uma funcionalidade também
pode fazer parte do núcleo da versão Vulkan implementada pelo driver.

| Medida | RADV debug | ps5vk |
| --- | --- | --- |
| Título e PID | PPSA99038, 116 | PPSA99039, 115 |
| API informada | 1.4.354 | 1.1.0 |
| Extensões de instância | 16 | 5 |
| Extensões de dispositivo | 221 | 3 |
| Criação da instância com KHR_surface e KHR_display | VK_SUCCESS | VK_SUCCESS |
| Criação com VK_PS5VK_missing_probe | VK_ERROR_EXTENSION_NOT_PRESENT (-7) | VK_ERROR_EXTENSION_NOT_PRESENT (-7) |
| Criação do dispositivo com KHR_swapchain após a recusa | VK_SUCCESS | VK_SUCCESS |

As oito extensões do ps5vk têm a mesma revisão no RADV. Só o RADV
anunciou as outras 11 de instância e 218 de dispositivo. Além das três
extensões habilitadas, a interseção inclui VK_KHR_get_physical_device_properties2,
VK_EXT_debug_report, VK_EXT_debug_utils, VK_KHR_sampler_mirror_clamp_to_edge
e VK_EXT_memory_budget. A presença dessas cinco foi verificada por enumeração.
O controle negativo usou um nome inventado. A rodada não testa as operações
de cada extensão nem apresenta quadros pela swapchain.

Os dois FSELF passaram na inspeção estática e os 571 arquivos por título
coincidiram por SHA-256 após leitura FTP em modo bruto. PS5Launcher abriu
e encerrou cada título. PS5Debug confirmou o ID e o PID em primeiro plano.
C++ e Rust concordaram nas consultas. Ambas as execuções obtiveram uma
fila válida, destruíram dispositivo e instância e terminaram com `result=OK`.

## Reprodução

No ambiente Docker dos testes Rust, execute cada variante com a árvore
ou os arquivos de entrada montados no caminho indicado.

```bash
bash tools/rust-radv.sh /radv radv-extensions
bash tools/rust-radv.sh /driver ps5vk-extensions
```

Use o arquivo RADV debug de Mesa `1ba9874`, a árvore ps5vk compilada
de `7d23e36` e o PayloadSDK `b83202b`. Após executar os títulos, copie
`vulkan-init.txt` de cada um para pastas separadas e compare os relatórios
na ordem abaixo.

```bash
python3 tools/rust_extensions.py radv/vulkan-init.txt ps5vk/vulkan-init.txt matrix.csv
```

| Relatório | SHA-256 |
| --- | --- |
| RADV | `7bc6ac0d6d68013a58949f270524475ad2d593763c0cbb0ce2a6ed57023f36f8` |
| ps5vk | `5d9d2cf36dfeb30fff0f410c7235bbf4a6a04c786c670e89c89c130955ced233` |
