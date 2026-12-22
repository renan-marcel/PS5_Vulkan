# PS5 Vulkan Rust Present

O título PPSA99034, código 5a32b51, apresenta diretamente a imagem Vulkan
pela extensão VK_KHR_display do RADV. O [runner de 256 casos](RUST_VULKAN_RUNNER_256.md)
permanece separado. O teste não abre um segundo renderizador de CPU.

## Critérios definidos antes da execução

A sequência tem 600 quadros em duas séries de 300. No console, a duração
aceita é de 8 a 30 segundos para a sequência completa em FIFO, incluindo a
recriação. O relógio é monotônico. Cada aquisição tem prazo de dois segundos
e cada espera de fence, cinco segundos. O prazo da sequência é conferido
antes de adquirir e ao concluir. Ele não interrompe uma chamada de driver
bloqueada, inclusive vkDeviceWaitIdle ou vkQueuePresentKHR.

- VKR-076–080. Conferir VK_KHR_surface, VK_KHR_display e VK_KHR_swapchain,
  selecionar entre todos os modos informados um de 1920 × 1080 entre 59 e
  61 Hz e validar a fila, o formato BGRA8 UNORM, o espaço sRGB, FIFO e o
  uso de anexo de cor com leitura por transferência.
- VKR-081–085. Para cada imagem adquirida, gravar e submeter um desenho,
  copiar três pixels, apresentar e esperar a fence antes da reutilização.
  Há um semáforo de conclusão por imagem. Os cantos superior esquerdo e
  inferior direito devem ser vermelho e azul. O centro codifica o índice
  do quadro nos canais vermelho e verde. Os três valores devem ser exatos.
- VKR-086–090. Após a primeira série, aguardar o dispositivo e criar a
  sucessora com oldSwapchain. Liberar as vistas, framebuffers, objetos de
  sincronização, pipeline e swapchains sem destruir as imagens emprestadas.
  Encerrar dispositivo e instância. Erros de aquisição ou apresentação
  interrompem a prova. Se a conclusão ficar incerta, o processo retém os
  recursos. Indisponibilidade, timeout, OUT_OF_DATE e SUBOPTIMAL são
  simulados no host. A recriação em execução normal é planejada.

## Execução

Na raiz do clone com Docker Desktop Linux x86-64, use PowerShell.

```powershell
./tools/rust-radv.ps1 -RustPresent -RadvArtifacts ../output/vulkan-rust/7ee1ab0/radv/debug/20261222-042707/artifacts
```

O Rust controla a ordem das chamadas, os prazos e o quadro da troca.
O adaptador C++ escolhe o modo, gerencia objetos Vulkan e confere a leitura.
Os shaders em rust/samples/present desenham um triângulo animado e uma barra
de progresso. A cor muda de turquesa para laranja no quadro 300, contando
a partir de zero. Ao terminar, a aplicação fica em espera com o último quadro.
O resultado é registrado em vulkan-init.txt. O monitor
`python tools/radv_monitor.py --seconds 90` confere a sequência e a limpeza.
A leitura ocorre antes da apresentação. A observação da TV complementa a
evidência de que a imagem chegou à saída.

## Evidências de 2026-12-22

C:/Dev/output/vulkan-rust/5a32b51/radv/debug/20261222-070234 contém
logs/host-present-mock.txt, logs/host-present.txt, reports/shaders.sha256 e
os manifestos. O lavapipe executou 600 quadros em superfície virtual
320 × 180, com 1800 amostras e uma recriação. O limite mínimo de duração
só vale para a TV. O alvo passou pela inspeção ELF/FSELF com zero erros.
SHA-256 do eboot.bin
`256c3109c9818581f7bd843a660dec1137e7905fadb878a26eaac6f42dc1ceaa`.

PS5 OK, PID 169. Os 571 arquivos conferiram por SHA-256 após uma
reconexão FTP. O RADV NAVI21 informou Vulkan 1.4.354 e três modos a
59,94 Hz. A superfície 1920 × 1080 usou BGRA8 UNORM e FIFO. Em 10009 ms,
600 aquisições, submissões, apresentações e esperas concluíram com sucesso.
As 1800 amostras coincidiram. A primeira série terminou em 5002 ms.
A segunda swapchain substituiu a primeira no quadro 300. Cada uma usou
suas três imagens 100 vezes por imagem. O log termina em result=OK após
a liberação das duas swapchains, da superfície, do dispositivo e da instância.

Consulte reports/ps5debug.json, reports/vulkan-init.txt, reports/rust-probe.txt,
logs/ps5-check.log, logs/ps5-reread.txt, reports/ftp.sha256 e EVIDENCE.sha256.
O teste cobre o caminho nominal de apresentação e recriação. A medição
inclui o custo do registro e das leituras. Não constitui benchmark de GPU
nem avaliação de conformidade Vulkan.
