<img src="assets/icon.svg" width="64" height="64" alt="">

# TokenKitty

Um gatinho em pixel art que mora na barra de tarefas do Windows e mostra quanto
ainda resta dos seus limites de uso do Claude, do Codex e do Antigravity.

*A pixel-art cat that lives on the Windows taskbar and shows how much of your
Claude, Codex and Antigravity usage limits is left.*

<p align="center">
  <img src="assets/screenshots/hero.png" width="560" alt="O gato na barra de tarefas com o popup de limites aberto">
</p>

Passe o mouse no gato pra ver o uso de cada assinatura e a hora em que reseta.
Ele vai ficando cansado conforme um limite chega perto do fim e dorme quando
algum acaba. Clique pra fazer carinho e arraste pra levar ele a outro canto.

<p align="center">
  <img src="assets/screenshots/welcome.png" width="400" alt="Balão de boas-vindas na primeira execução">
  <img src="assets/screenshots/customize.png" width="260" alt="Janela Personalizar gatinho, com nome e cor">
</p>

Dê um nome pro gato e escolha uma das 7 raças, ou qualquer outra cor:

<p align="center">
  <img src="assets/screenshots/breeds.png" alt="As 7 raças: laranja, cinza, preto, branco, frajola, siamês e tricolor">
</p>

*As imagens são mockups do design.*

## Baixar e instalar

1. Abra a página de [Releases](../../releases/latest).
2. Baixe `tokenkitty-windows-x64.zip` e extraia em uma pasta sua
   (por exemplo `%LOCALAPPDATA%\Programs\TokenKitty`).
3. Rode `tokenkitty.exe`. Os provedores que já estão logados neste PC
   se conectam sozinhos. Para conectar ou desconectar os outros, clique com o
   botão direito no ícone da bandeja e escolha **Gerenciar provedores…**.

O executável ainda não é assinado, então o Windows SmartScreen pode avisar
"O Windows protegeu o computador". Clique em **Mais informações → Executar assim mesmo**.

Para iniciar junto com o Windows, clique com o botão direito no ícone da bandeja
e marque **Iniciar com o Windows**.

### Requisitos

- Windows 10 ou 11 (x64).
- Para cada provedor, a ferramenta oficial já logada neste PC
  (Claude Code, Codex CLI ou Antigravity). O TokenKitty só lê os dados locais
  dessas ferramentas e consulta os limites da conta ativa a cada 3 minutos.

## Onde ficam os dados

- Configuração: `%APPDATA%\TokenKitty\config.json`
- Cópia privada do Antigravity CLI (opcional): `%LOCALAPPDATA%\TokenKitty\bin`

Quem usava a versão antiga (Limitten) tem as pastas migradas automaticamente
na primeira execução.

## Compilar a partir do código

Precisa do [Rust](https://rustup.rs) estável (edição 2024).

```powershell
git clone https://github.com/EnzoBonomi01/tokenkitty.git
cd tokenkitty
cargo build --release
.\target\release\tokenkitty.exe
```

Flags úteis para desenvolvimento: `--demo`, `--show-popup`, `--welcome`,
`--customize`, `--breed <raça>`.

Quer contribuir? Leia o [`CONTRIBUTING.md`](CONTRIBUTING.md). Para reportar
uma falha de segurança, veja a [política de segurança](.github/SECURITY.md).

Antes de abrir um PR, rode:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Publicar uma versão

Crie e envie uma tag `v*` (por exemplo `v0.1.0`). O workflow
[`release.yml`](.github/workflows/release.yml) compila o executável no Windows
e anexa o `.zip` a uma Release do GitHub.

## Licença

[MIT](LICENSE).
