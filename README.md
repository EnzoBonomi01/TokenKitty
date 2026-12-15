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

Você tem duas opções:

1. **Baixar o executável pronto** na página de Releases. É o caminho mais
   rápido, mas o executável não é assinado, então o Windows 11 pode bloqueá-lo
   e aí é preciso desativar uma proteção do sistema.
2. **Fazer um fork do projeto e compilar no seu PC.** Dá um pouco mais de
   trabalho e exige o Rust instalado.

### Opção 1: executável pronto

1. Abra a página de
   [Releases](https://github.com/EnzoBonomi01/TokenKitty/releases/latest).
2. Baixe `tokenkitty-windows-x64.zip` e extraia em uma pasta sua.
3. Rode `tokenkitty.exe`.

Se aparecer "O controle inteligente de aplicativos bloqueou um aplicativo que
pode não ser seguro", o Windows não oferece como liberar só o TokenKitty. Para
usar o executável pronto, desative essa proteção em **Segurança do Windows →
Controle de aplicativos e do navegador → Configurações do Controle Inteligente
de Aplicativos**. Isso vale para todos os programas do PC, então avalie antes.

Se aparecer "O Windows protegeu o computador" (SmartScreen), clique em
**Mais informações → Executar assim mesmo**.

### Opção 2: compilar a partir do seu fork

1. Instale o [Git](https://git-scm.com). Depois, baixe o `rustup-init.exe`
   (x64) na [página do Rust](https://rust-lang.org/tools/install/) e execute-o
   com as opções padrão. Ele instala o Rust e o **Cargo**, que compila o
   projeto. Se solicitado, instale as ferramentas do Visual Studio para
   **Desenvolvimento para desktop com C++**.

2. **Feche todas as janelas do Windows Terminal e do PowerShell.** Abra o
   PowerShell de novo pelo menu Iniciar e confira se os dois comandos mostram
   as versões instaladas.

   ```powershell
   git --version
   cargo --version
   ```

   Se aparecer **“O termo 'cargo' não é reconhecido”**, verifique se o Cargo
   está na pasta padrão.

   ```powershell
   Test-Path "$HOME\.cargo\bin\cargo.exe"
   ```

   - `False` — volte ao passo 1, conclua a instalação do Rust e repita o passo 2.
   - `True` — o Cargo está instalado. Adicione a pasta ao `PATH` só nesta
     janela e confira a versão novamente.

     ```powershell
     $env:Path = "$HOME\.cargo\bin;$env:Path"
     cargo --version
     ```

3. Quando as duas versões aparecerem, continue no mesmo PowerShell.
   **Se já clonou o projeto**, use `Set-Location "caminho da pasta do projeto"`
   com o caminho da sua pasta e vá para o passo 4. Caso contrário, clique em
   **Fork** no GitHub e clone o fork trocando `<seu-usuario>` pelo seu usuário.

   ```powershell
   git clone https://github.com/<seu-usuario>/TokenKitty.git
   Set-Location TokenKitty
   ```

4. Na pasta do projeto, onde fica o `Cargo.toml`, compile o TokenKitty.

   ```powershell
   cargo build --release
   ```

5. Copie o executável para uma pasta fixa e rode a partir dela. Assim uma
   nova compilação não esbarra no gato que está rodando, e o início automático
   aponta sempre para o mesmo lugar.

   ```powershell
   $dest = "$env:LOCALAPPDATA\Programs\TokenKitty"
   New-Item -ItemType Directory -Force $dest | Out-Null
   Copy-Item .\target\release\tokenkitty.exe $dest
   & "$dest\tokenkitty.exe"
   ```

Para atualizar, sincronize o seu fork no GitHub (**Sync fork**) e rode
`git pull` na pasta do projeto. Confira a versão com `cargo --version`.
Se o PowerShell não reconhecer o comando, repita o ajuste do `PATH` do
passo 2 nessa janela. Feche o gato (**Sair** na bandeja) e repita os
passos 4 e 5.

O Controle Inteligente de Aplicativos também pode bloquear a compilação local.
Se isso acontecer, vale a mesma orientação da opção 1.

### Depois de instalar

- Os provedores que já estão logados neste PC se conectam sozinhos. Para
  conectar ou desconectar os outros, clique com o botão direito no ícone da
  bandeja e escolha **Gerenciar provedores…**.
- Para iniciar junto com o Windows, clique com o botão direito no ícone da
  bandeja e marque **Iniciar com o Windows**.

### Requisitos dos provedores

- Windows 10 ou 11 (x64).
- Para cada provedor, a ferramenta oficial já logada neste PC
  (Claude Code, Codex CLI ou Antigravity). O TokenKitty atualiza os limites
  da conta ativa a cada 3 minutos.

## Onde ficam os dados

- Configuração: `%APPDATA%\TokenKitty\config.json`
- Cópia privada do Antigravity CLI (opcional): `%LOCALAPPDATA%\TokenKitty\bin`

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
