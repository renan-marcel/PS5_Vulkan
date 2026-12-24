# Contador de FPS nos testes de apresentação

Os títulos de apresentação e de [carga gráfica](GRAPHICS_BENCHMARKS.md)
mostram o FPS na TV e gravam o mesmo cálculo no relatório.

```text
60 FPS
GPU 12.4 MS     (somente nos modos stress)
```

## Comportamento

- O FPS é a quantidade de quadros dividida pelo tempo entre os retornos de
  `vkQueuePresentKHR`. O número muda a cada 30 quadros e, antes da primeira
  janela completa, aparece `--`.
- `GPU` é a média dos timestamps do render pass da cena na mesma janela.
  Ela mostra a folga quando a sincronização FIFO mantém o FPS em 60.
- O relatório traz uma linha por rodada, com a média dos 599 intervalos e a
  janela completa mais lenta. A recriação da swapchain no quadro 300 e a
  gravação do log fazem parte do tempo.

```text
fps pass=0 frames=600 average=59.940 worst=59.871
overlay pass=0 text="60 FPS|GPU 0.3 MS" pixels=43092 match=1
```

- Ao fim de cada rodada, um quadro extra repete o último, fora dos 600 medidos.
  O painel é copiado da GPU e todos os seus pixels são comparados com o texto
  esperado. Uma diferença reprova o teste. A cópia fica fora da rodada porque
  o ps5vk a executa na CPU, o que alongaria um quadro medido.
- Logs anteriores, sem essas linhas, continuam aceitos pelos validadores.

## Decisão

| Opção | Efeito |
| --- | --- |
| **Segundo render pass com `vkCmdClearAttachments`** (adotada) | Sem shader ou pipeline novos. O desenho começa depois do segundo timestamp. |
| Desenhar no fragment shader da cena | Aumentaria o custo medido em todos os perfis. |
| Pipeline próprio para o texto | Mais objetos Vulkan para o mesmo resultado. |

O painel fica no canto superior esquerdo, com margem de 5%, e não cobre os
três pixels verificados pelo teste. O tempo de GPU da cena não inclui o painel.
Os intervalos da CPU (`record`, `submit`, `wait`) incluem o seu custo.
Os modos continuam em FIFO. O teste de 256 casos não apresenta quadros e não
tem contador.
