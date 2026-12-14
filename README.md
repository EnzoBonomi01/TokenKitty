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

## Instalar

O jeito recomendado é compilar o TokenKitty no seu próprio PC, a partir do
seu fork.

### Requisitos

- Windows 10 ou 11 (x64).
- [Rust](https://rustup.rs) estável. Na instalação, aceite instalar o Visual
  Studio Build Tools com **Desenvolvimento para desktop com C++**: o Rust usa
  o linker da Microsoft.
- [Git](https://git-scm.com).
- Para cada provedor, a ferramenta oficial já logada neste PC
  (Claude Code, Codex CLI ou Antigravity). O TokenKitty atualiza os limites
  da conta ativa a cada 3 minutos.

### Passo a passo

1. Faça um fork deste repositório no GitHub (botão **Fork**).
2. Clone o seu fork e compile:

   ```powershell
   git clone https://github.com/<seu-usuario>/TokenKitty.git
   cd TokenKitty
   cargo build --release
   ```

3. Copie o executável para uma pasta fixa e rode a partir dela. Assim uma
   nova compilação não esbarra no gato que está rodando, e o início automático
   aponta sempre para o mesmo lugar:

   ```powershell
   $dest = "$env:LOCALAPPDATA\Programs\TokenKitty"
   New-Item -ItemType Directory -Force $dest | Out-Null
   Copy-Item .\target\release\tokenkitty.exe $dest
   & "$dest\tokenkitty.exe"
   ```

4. Os provedores que já estão logados neste PC se conectam sozinhos. Para
   conectar ou desconectar os outros, clique com o botão direito no ícone da
   bandeja e escolha **Gerenciar provedores…**.
5. Para iniciar junto com o Windows, clique com o botão direito no ícone da
   bandeja e marque **Iniciar com o Windows**.

Para atualizar, sincronize o seu fork no GitHub (**Sync fork**), rode
`git pull`, feche o gato (**Sair** na bandeja), compile de novo e repita o
passo 3.

### Executável pronto (Releases)

Cada versão também tem um `tokenkitty-windows-x64.zip` na página de
[Releases](https://github.com/EnzoBonomi01/TokenKitty/releases/latest), mas o
executável não é assinado. Por isso:

- Com o **Controle Inteligente de Aplicativos** do Windows 11 ativado, o
  Windows pode bloquear o TokenKitty sem oferecer como liberar só ele. Se isso
  acontecer, para usar o executável pronto é preciso desativar essa proteção em **Segurança do
  Windows → Controle de aplicativos e do navegador → Configurações do Controle
  Inteligente de Aplicativos**. Isso vale para todos os programas do PC, então
  avalie antes. Essa proteção também pode bloquear a compilação local.
- Com ela desativada, o SmartScreen ainda pode avisar "O Windows protegeu o
  computador". Clique em **Mais informações → Executar assim mesmo**.

## Onde ficam os dados

- Configuração: `%APPDATA%\TokenKitty\config.json`
- Cópia privada do Antigravity CLI (opcional): `%LOCALAPPDATA%\TokenKitty\bin`

Quem usava a versão antiga (Limitten) tem as pastas migradas automaticamente
na primeira execução.

## Desenvolvimento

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
