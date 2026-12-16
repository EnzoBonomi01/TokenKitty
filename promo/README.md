# Vídeo de demonstração (30 s)

Vídeo promocional do TokenKitty em 1920×1080, 30 fps:
[`out/tokenkitty-promo.mp4`](out/tokenkitty-promo.mp4).

| Tempo | Cena | Feita com |
| --- | --- | --- |
| 0–4,5 s | Pergunta de abertura e logo; o gato entra pela barra de tarefas | HyperFrames |
| 4,5–19,5 s | O gato anda, o popup abre, o uso sobe, ele cansa, dorme, acorda no reset e ganha carinho | Remotion |
| 4,5–19,5 s | Legendas sobre a cena do produto | HyperFrames |
| 19,5–24,5 s | As 7 raças | HyperFrames |
| 24,5–30 s | Encerramento com o link do repositório | HyperFrames |

A cena do produto é renderizada pelo Remotion (`remotion/DesktopDemo.tsx`) e
entra como clipe de vídeo na composição HyperFrames (`hyperframes/index.html`),
que gera o MP4 final.

Os sprites são os do app: `sprite-export` desenha os 16 quadros das 7 raças com
o `tokenkitty-core`, pixel a pixel como o app desenha. Os valores de uso são
sintéticos.

## Gerar de novo

Requer Node 22, Rust e ffmpeg.

```bash
npm install
npm run build
```

`npm run build` exporta os sprites, renderiza a cena do Remotion e depois o
vídeo final do HyperFrames. Para editar, use `npm run remotion:studio` ou
`npm run hf:preview`.
