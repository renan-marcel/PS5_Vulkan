# Referência Vulkan com Rust 1.0.0-rc.1

Este pacote contém as fontes Rust, dois exemplos Linux com a mesma ponte
C++ e um arquivo estático para ligação no PS5. A versão identifica a
aplicação de referência. A versão Vulkan depende do driver.

No Linux x86-64 use Rust 1.91.1 com rustfmt, Clippy e o alvo
`x86_64-unknown-freebsd`, Clang e LLVM 19, o loader Vulkan e um ICD.
Forneça os headers Vulkan e vk_video do Mesa 1ba9874. A partir da raiz
extraída do pacote, execute o exemplo com o manifesto do ICD escolhido.

```bash
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
bash rust/template/build.sh /tmp/vkr-out /caminho/mesa/include
cd /tmp/vkr-out
sha256sum -c SHA256SUMS
./host/query
./host/transfer
```

O build usa Cargo offline e requer a ferramenta Rust e o alvo já instalados.
`query` compara propriedades e famílias de filas entre C++ e Rust.
`transfer` usa memória coerente, uma cópia de 4096 bytes no offset 4
e 106 pares de submissões. A saída inclui tempos monotônicos em ns e
a soma dos bytes das duas alocações Vulkan. Cada par executa C++ primeiro.
O arquivo `ps5/libvkr_reference.a` requer o adaptador C++, os stubs e o
driver no título final. A aplicação PS5 é montada no repositório PS5_Vulkan
por `tools/rust-radv.sh` nos modos radv-reference e ps5vk-reference.

O chamador mantém contexto, ponteiros de função, referência e diagnóstico
válidos até o retorno síncrono. Rust não adquire esses ponteiros.
`vkr_reference` retorna 0 no sucesso, -1 em erro de validação ou execução
e 2 se a espera falhar. Nesse último caso o título retém os recursos até
o fim do processo. Consulte o último estágio em `transfer.log` e o campo
`offset` em divergências. Para mudar a entrada, ajuste o controle e o
comprimento do array Rust em conjunto. O contrato atual fixa 1024 palavras.

O código desta amostra usa GPL-3.0-or-later. Consulte LICENSE e NOTICE.md.
SDK, headers Vulkan, drivers e ferramentas de compilação são dependências externas.
