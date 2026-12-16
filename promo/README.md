# Vídeo de demonstração (20 s)

Vídeo do TokenKitty em 1920×1080, 30 fps:
[`out/tokenkitty-promo.mp4`](out/tokenkitty-promo.mp4).

O gato anda numa barra de tarefas do Windows 11 à direita. Passe o mouse e o
popup de limites abre; o uso sobe até ele cansar e dormir. O limite reseta, ele
acorda, ganha carinho e experimenta as 7 raças. No topo ficam o nome e o
link do repositório; abaixo, à esquerda, uma lista
"Como funciona" acende cada passo no momento em que ele acontece.

- `remotion/DesktopDemo.tsx`: a área de trabalho, feita com Remotion.
- `hyperframes/index.html`: a lista à esquerda e o vídeo final, feitos com
  HyperFrames, com a cena do Remotion como clipe.
- `sprite-export`: desenha os 16 quadros das 7 raças com o `tokenkitty-core`,
  pixel a pixel como o app.
- `scripts/taskbar-icons.mjs`: gera os ícones da barra e o do GitHub no topo a partir do
  `simple-icons` (CC0) e do `@lobehub/icons-static-svg` (MIT). Os ícones do
  Windows e do Chrome são desenhados no próprio script.

Os valores de uso são sintéticos.

## Gerar de novo

Requer Node 22, Rust e ffmpeg.

```bash
npm install
npm run build
```

Para editar, use `npm run remotion:studio` ou `npm run hf:preview`.
