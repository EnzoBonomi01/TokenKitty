# Contribuindo com o TokenKitty

Obrigado pelo interesse! Issues e pull requests são bem-vindos.

## Antes de começar

- Para bugs, abra uma issue com a versão do Windows, a versão do TokenKitty e
  os passos para reproduzir.
- Para mudanças maiores (nova raça, novo provedor, novo comportamento), abra
  uma issue antes para combinar a ideia.

## Ambiente

Precisa do Windows 10 ou 11 e do [Rust](https://rustup.rs) estável
(edição 2024).

```powershell
git clone https://github.com/EnzoBonomi01/tokenkitty.git
cd tokenkitty
cargo run -p tokenkitty -- --demo
```

`--demo` usa dados de uso fictícios, sem precisar de login em nenhum provedor.
Outras flags úteis: `--show-popup`, `--welcome`, `--customize`,
`--breed <raça>`.

## Pull requests

1. Crie uma branch a partir da `main`.
2. Mantenha o PR focado em uma mudança só.
3. Rode as verificações (o CI roda as mesmas):

   ```powershell
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

4. Para mudanças visuais, inclua um print ou GIF do gato ou da janela.
5. Nunca coloque tokens, credenciais ou dados reais da sua conta em testes,
   prints ou logs.

A estrutura do código está descrita em [`AGENTS.md`](AGENTS.md).

Ao contribuir, você concorda que sua contribuição é licenciada sob a
[licença MIT](LICENSE) do projeto.
