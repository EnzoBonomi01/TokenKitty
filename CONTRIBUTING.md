# Contribuindo com o TokenKitty

Obrigado pelo interesse! Issues e pull requests são bem-vindos.

## Antes de começar

- Para bugs, abra uma issue com a versão do Windows ou do macOS, a versão do
  TokenKitty e os passos para reproduzir.
- Para mudanças maiores (nova raça, novo provedor, novo comportamento), abra
  uma issue antes para combinar a ideia.

## Testes locais

Use o Docker Desktop no modo de contêineres Linux e execute o script pelo Git Bash.

```bash
git clone https://github.com/EnzoBonomi01/tokenkitty.git
cd tokenkitty
bash scripts/test-isolated.sh
```

O script copia o código atual para um contêiner descartável e roda os
testes portáteis sem montar sua pasta de trabalho. O GitHub Actions verifica
a formatação, o Clippy, os testes e a compilação no Windows e no macOS.

## Interface do Windows e do Mac

Use uma máquina virtual descartável com Windows 10 ou 11, ou com macOS 13 ou
mais novo, perfil limpo e [Rust](https://rustup.rs) estável. Dentro da VM, na
pasta do projeto, rode

```powershell
cargo run -p tokenkitty -- --demo
```

`--demo` usa dados de uso fictícios, sem precisar de login em nenhum provedor.
Outras flags úteis: `--show-popup`, `--welcome`, `--customize`,
`--breed <raça>`.

## Pull requests

1. Crie uma branch a partir da `main`.
2. Mantenha o PR focado em uma mudança só.
3. Rode os testes isolados e indique qualquer verificação pendente.
4. Para mudanças visuais, capture somente a janela do app dentro da VM.
   Se faltar o ambiente isolado, deixe essa etapa pendente.
5. Nunca coloque tokens, credenciais ou dados reais da sua conta em testes,
   prints ou logs.

A estrutura do código está descrita em [`AGENTS.md`](AGENTS.md).

Ao contribuir, você concorda que sua contribuição é licenciada sob a
[licença MIT](LICENSE) do projeto.
