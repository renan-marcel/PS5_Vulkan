# PS5 Vulkan Rust Probe (PPSA99026)

O controle é o PS5 Vulkan Compatibility Probe, PPSA99999. O usuário confirmou
a interface funcionando no PS5. Esta variante mantém a interface, o CRT,
o servidor e o ciclo de vida do C++ original. Não liga RADV.

O [patch](../../rust/bridge/title.patch) aplica apenas à cópia de build.
No início de main, o [adaptador](../../rust/bridge/title.hpp) chama o incremento
Rust com 41. Passa o 42 resultante à segunda função Rust e verifica que o
callback C++ recebeu 42 exatamente uma vez e retornou 43. A interface
prossegue mesmo se a sonda falhar. A aparência da tela não confirma a FFI.

## Reprodução no Docker

Use Bash na raiz de um clone limpo com as dependências nativas, Rust 1.91.1,
Clang 19, os três clones em /work e o volume /output. As duas primeiras
execuções verificam as revisões. Use o diretório de release impresso pelo
script para localizar a biblioteca. O código do controle fica intacto.

```bash
set -euo pipefail
export PS5_PAYLOAD_SDK_FORK=/work/PS5_PayloadSDK
export PS5_MESA_FORK=/work/PS5_Mesa
bash tools/rust-test.sh host
work=$(mktemp -d)
bash tools/rust-test.sh release | tee "$work/release-path"
out=$(head -1 "$work/release-path")
git archive HEAD | tar -xC "$work"
cd "$work"
git apply rust/bridge/title.patch
cp "$out/artifacts/libps5vk_probe.a" rust/
make doctor
make deps
make APP_STATIC_ARCHIVES=".deps/native/ps5-payload-sdk/target/lib/libps5platform.a rust/libps5vk_probe.a"
make inspect INSPECT_FILE=dist/PPSA99026/eboot.bin
llvm-nm --defined-only build/llvm-pie.elf | grep -E 'ps5vk_rust_|probe_increment'
```

Publique somente dist/PPSA99026. Depois de abrir o título, leia
`/data/homebrew/PPSA99026/rust-probe.txt` por FTP. O conteúdo esperado é

```text
begin C++ -> Rust -> C++
probe input=41 output=42
callback input=42 calls=1 output=43
result=OK
```

O arquivo é reaberto em modo de escrita a cada inicialização. Confira a
data do arquivo e guarde uma cópia antes de repetir. Um arquivo ausente,
antigo ou incompleto não valida a execução física.
