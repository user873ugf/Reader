# Inventário: referências ao projeto antigo (PdfCraft / ArtCraft / Storyteller)

Levantamento feito no repositório `user873ugf/Reader` (commit `deb20c3`, antes das mudanças). A lista completa, linha a linha (16.326 linhas + 117 nomes de arquivo), está em `inventario-completo.csv` (nos arquivos do projeto).

## Resumo por categoria

| Categoria | Linhas | Arquivos | Arquivos com o nome no caminho |
|---|---:|---:|---:|
| Links de comunidade (Discord/Matrix) | 38 | 17 | 0 |
| Site do projeto antigo (getartcraft.com, storyteller.ai, pdfcraft.dev) | 42 | 9 | 0 |
| Marca ArtCraft (nome, equipe, launcher) | 195 | 51 | 8 |
| Empresa Storyteller / IDs ai.storyteller.* | 103 | 35 | 14 |
| Organização GitHub storytold (repos, dependências, padrões) | 427 | 85 | 0 |
| Nome do app PdfCraft (textos, crates, binários, variáveis) | 15492 | 1129 | 95 |
| Outros apps da suíte antiga | 29 | 21 | 0 |

## Itens que exigem atenção (o que o usuário vê ou o que se conecta ao projeto antigo)

| O quê | Onde | O que foi feito |
|---|---|---|
| Atualizador automático baixava releases de `storytold/pdfcraft` | `crates/ui-egui/src/lib.rs:13-19` (`craft::update::suite::PDFCRAFT`) | Agora o app se descreve sozinho e só consulta `user873ugf/Reader` |
| Links da Ajuda, Sobre, tela inicial, CLI (Discord, site, GitHub) | `crates/engine/src/links.rs:7-31`, `crates/engine/src/commands.rs:469`, `apps/pdfcraft-cli/src/main.rs:106,209` | Trocados por `https://example.com/community`, `https://example.com`, `https://example.com/apps/myapp` e o seu GitHub |
| Botão "Discord" na barra de título e card da comunidade | `crates/ui-egui/src/chrome.rs:122-125`, `crates/ui-egui/src/home.rs:170-180`, `crates/ui-egui/src/menus.rs:222` | Virou "Community" (`help.community`) |
| Logos ArtCraft (marca registrada, licença exige remoção em forks) | `docs/brand/*` (8 imagens + `LICENSE-brand.txt`), embutidos em `crates/ui-egui/src/brand.rs:8` e `crates/ui-egui/src/dialogs/about.rs:9-13` | Removidos; no lugar, o logo próprio em `docs/brand/logo.svg` |
| Ícone do app (leão gravado em vermelho) | `assets/app-icon/*` (svg, png 16–1024, .ico, .icns, nightly) | Substituídos pelo logo próprio (anel branco entre dois arcos, em fundo preto) |
| Fundo do instalador macOS com o nome "PdfCraft" | `packaging/macos/dmg/background.svg/.tiff`, `dmg-layout.DS_Store` | Nome removido, cores trocadas, arquivos regenerados |
| ID do app `ai.storyteller.pdfcraft` (Linux, macOS, Flatpak, Windows) | 117 ocorrências, ex.: `packaging/linux/*.desktop`, `*.metainfo.xml.in:10,22,25`, `packaging/windows/pdfcraft.wxs:20-22` | `com.example.myapp` |
| E-mail de mantenedor `pdfcraft@storyteller.ai` | `packaging/linux/package.sh:51` | `maintainers@example.com` |
| Créditos de 98 contribuidores e 13 modelos no "Sobre" | `contributors/contributors.json`, `contributors/people.toml` | Trocados por uma entrada sua (`@user873ugf`, nome "Project Owner" como placeholder) |
| Seções do README: logo, Discord, "Crafting Apps", comunidade | `README.md:1-8, 34, 53, 76-83, 566-634` | Removidas ou trocadas por placeholders |
| Nome do app em textos, crates, binários e variáveis de ambiente | 15.492 linhas em 1.129 arquivos (`pdfcraft`, `PdfCraft`, `PDFCRAFT`...) | `myapp` / `MyApp` / `MYAPP`; pastas `apps/pdfcraft*` viraram `apps/myapp*` |

## O que ficou de propósito (decisão sua)

- **Aviso de copyright original** em `LICENSE-MIT:3` e `NOTICE:2`. As licenças MIT e Apache exigem manter esse aviso em cópias e derivados, então ele não pode ser removido.
- **Dependências de `storytold`**: as bibliotecas `craft-*` (`Cargo.toml`, `Cargo.lock`, ~170 linhas), as traduções (`craft-i18n`) e as fontes (`craft-fonts`) vêm do GitHub da organização antiga. Sem elas o programa não compila. Para sair delas é preciso fazer um fork dessas bibliotecas.
- **CI do GitHub** (`.github/workflows/*`, 21 linhas) usa os workflows compartilhados `storytold/craft-common-actions`, além de SonarCloud, CodeRabbit e assinatura de nightly configurados para a organização antiga (`sonar-project.properties`, `.coderabbit.yaml`, `.github/nightly-signing-policy.json`).
- **`AGENTS.md`**: regras de contribuição da organização antiga (cita `storytold/craft-contrib`). Só a linha sobre os logos foi ajustada.
- **Migração de configurações do "PrintCraft"** (nome mais antigo do app): `apps/myapp/src/main.rs:241-253`, `crates/ui-egui/src/app/settings.rs:378-427`. É código que importa as configurações do app antigo, se existirem.
- **Histórico** em `ROADMAP.md` e `docs/`: o nome foi trocado, mas as entradas ainda descrevem a história do projeto original.
- **Capturas de tela** em `docs/images/*.png`: foram só renomeadas e ainda mostram a interface antiga (ver nota no PR).
- **Prefixo `ai.storyteller.` do canal nightly** (`ai.storyteller.myapp.nightly`): a biblioteca `craft_nightly` fixa esse prefixo na pasta de perfil do nightly, então ele foi mantido para o nightly continuar funcionando. A versão estável já usa `com.example.myapp`.
- **Perfil de cor sRGB com a descrição "sRGB (PdfCraft)"**: vem da biblioteca `craft-cms` e vai dentro dos PDF/A gerados. Também só muda com fork da biblioteca.
- **Traduções**: os textos com o nome antigo mudaram de chave, então nesses textos o app mostra inglês até as traduções serem refeitas.

## Testes

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` e `cargo xtask assets`: passaram.
- `cargo test --workspace`: 4 testes quebraram por causa da troca de nome e foram corrigidos (id do nightly, quebra de linha de um texto de exemplo, perfil ICC, créditos da janela Sobre).
- O app abre de verdade: o teste `startup_log` sobe o programa num X virtual e passa; captura da tela inicial em `tela-inicial-myapp.png`.
- 43 testes não rodam neste ambiente de nuvem e não têm relação com a troca: 40 precisam de placa de vídeo (wgpu "No adapter found"), 1 precisa rodar sem root, 1 precisa do catálogo de traduções e 1 precisa do conversor de Office.

## Placeholders usados

| Antes | Depois |
|---|---|
| PdfCraft / pdfcraft / PDFCRAFT | MyApp / myapp / MYAPP |
| ArtCraft / Storyteller (empresa/equipe) | MyOrg |
| `ai.storyteller.pdfcraft` | `com.example.myapp` |
| `discord.gg/artcraft` | `https://example.com/community` |
| `getartcraft.com` | `example.com` |
| `github.com/storytold/pdfcraft` | `github.com/user873ugf/Reader` |
| Cor da marca `#b70228` | `#2563eb` |

## Lista detalhada (fora o nome do app e a org do GitHub, que estão no CSV)

### Links de comunidade (Discord/Matrix)

- `README.md:34` — <a href="https://discord.gg/artcraft"><img alt="Join the ArtCraft community on Discord" src="https://img.shields.io/badge/Join%20us%20on%20Discord-586
- `README.md:53` — > games &mdash; if you make things, you're one of us. **[Come say hi on Discord](https://discord.gg/artcraft).**
- `README.md:78` — - **Discord: [discord.gg/artcraft](https://discord.gg/artcraft)**. This is the fastest way to get help and share feedback. The app has a Discord butto
- `README.md:596` — <a href="https://discord.gg/artcraft"><img alt="Join the ArtCraft community on Discord" src="https://img.shields.io/badge/Join%20us%20on%20Discord-586
- `README.md:602` — Our Discord is where artists of every kind hang out: people who paint, shoot, draw, cut film,
- `README.md:609` — <a href="https://discord.gg/artcraft"><b>discord.gg/artcraft</b></a> ·
- `ROADMAP.md:537` — - **2026-10-15 (M3, closable community card):** The ArtCraft community card on Home has a close button that hides it for the rest of the run; it retur
- `ROADMAP.md:869` — - Community links: Discord button in the title bar, plus Home, About, Help menu, CLI and README.
- `apps/pdfcraft-cli/src/main.rs:106` — help and feedback: https://discord.gg/artcraft"
- `apps/pdfcraft-cli/src/main.rs:209` — stdout_line(format_args!("Discord: {}  (help and feedback)", pdfcraft_engine::links::DISCORD))?;
- `crates/engine/src/commands.rs:469` — c("help.discord", "Join the ArtCraft Discord", HELP, None, Nothing, "messages-square"),
- `crates/engine/src/links.rs:10` — pub const DISCORD: &str = "https://discord.gg/artcraft";
- `crates/engine/src/links.rs:25` — /// In the order they are shown. Discord comes first: it is where people get help fastest.
- `crates/engine/src/links.rs:27` — Link { command: "help.discord", label: "Join the ArtCraft Discord", url: DISCORD, icon: "messages-square" },
- `crates/ui-egui/src/chrome.rs:122` — Button::command("help.discord")
- `crates/ui-egui/src/chrome.rs:123` — .label("Discord")
- `crates/ui-egui/src/chrome.rs:125` — .tooltip(tl!("Join the ArtCraft Discord"))
- `crates/ui-egui/src/dialogs/about.rs:37` — let label = if i == 0 { tl!("Join our Discord") } else { tl!(l.label) };
- `crates/ui-egui/src/home.rs:177` — let _ = Text::new(tl!("Get help, share feedback and follow development on Discord.").to_string()).show(ui);
- `crates/ui-egui/src/home.rs:180` — let label = if i == 0 { tl!("Join our Discord") } else { tl!(link.label) };
- `crates/ui-egui/src/menus.rs:222` — &["help.shortcuts", SEP, "help.app_page", "help.github", "help.website", "help.discord", SEP, "help.check_updates", SEP, "help.about"];
- `crates/ui-egui/tests/it/links.rs:34` — assert!(h.query_by_label("Join our Discord").is_none());
- `crates/ui-egui/tests/it/links.rs:76` — fn embedded_mode_hides_community_links_and_discord_button() {
- `crates/ui-egui/tests/it/links.rs:81` — assert!(h.query_by_label("Join our Discord").is_none());
- `crates/ui-egui/tests/it/links.rs:85` — assert!(h.query_by_label("Discord").is_none());
- `crates/ui-egui/tests/it/ui.rs:1051` — let discord = h.get_by_label("Discord").rect();
- `crates/ui-egui/tests/it/ui.rs:1052` — assert!(open.right() <= discord.left(), "Open {open:?} must not run under Discord {discord:?}");
- `crates/ui-egui/tests/it/ui.rs:1060` — // Seven and twenty tabs: Open stays in sight left of Discord.
- `crates/ui-egui/tests/it/ui.rs:1066` — let (open, discord) = (h.get_by_label("Open…").rect(), h.get_by_label("Discord").rect());
- `crates/ui-egui/tests/it/ui.rs:1067` — assert!(open.right() <= discord.left(), "Open {open:?} stays left of Discord {discord:?} with seven tabs");
- `crates/ui-egui/tests/it/ui.rs:1074` — let discord = h.get_by_label("Discord").rect();
- `crates/ui-egui/tests/it/ui.rs:1075` — assert!(open.left() > 0.0 && open.right() <= discord.left(), "Open {open:?} stays in sight left of Discord {discord:?}");
- `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in:25` — <url type="contact">https://discord.gg/artcraft</url>
- `packaging/macos/Credits.rtf:9` — Help and feedback: {\field{\*\fldinst{HYPERLINK "https://discord.gg/artcraft"}}{\fldrslt discord.gg/artcraft}}\
- `packaging/macos/package.sh:127` — # the website and Discord links the in-app About dialog has (#1287).
- `packaging/web/README.md:190` — \| '?embedded' \| Hide external community links (welcome screen card and header bar Discord button) \|
- `packaging/windows/pdfcraft.wxs:22` — <Property Id="ARPHELPLINK" Value="https://discord.gg/artcraft" />
- `vendor/winit/README.md:22` — Join us in our [![Matrix](https://img.shields.io/badge/Matrix-%23rust--windowing%3Amatrix.org-blueviolet.svg)](https://matrix.to/#/#rust-windowing:mat

### Site do projeto antigo (getartcraft.com, storyteller.ai, pdfcraft.dev)

- `README.md:2` — <a href="https://getartcraft.com/">
- `README.md:38` — <a href="https://getartcraft.com/apps/pdfcraft"><b>PdfCraft on getartcraft.com</b></a> ·
- `README.md:39` — <a href="https://getartcraft.com/">ArtCraft</a> ·
- `README.md:40` — <a href="https://getartcraft.com/apps">All Crafting Apps</a>
- `README.md:76` — PdfCraft is part of [ArtCraft](https://getartcraft.com). Come say hello, get help and follow development:
- `README.md:80` — - **Web page:** [getartcraft.com/apps/pdfcraft](https://getartcraft.com/apps/pdfcraft)
- `README.md:463` — **New to PdfCraft?** Download it from the [PdfCraft page on getartcraft.com](https://getartcraft.com/apps/pdfcraft). That's the easiest way to install
- `README.md:569` — [ArtCraft](https://getartcraft.com/) team, each written from scratch in Rust and each able to
- `README.md:574` — \| <img src="https://raw.githubusercontent.com/storytold/photocraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.photocraft.png" alt="" widt
- `README.md:575` — \| <img src="https://raw.githubusercontent.com/storytold/vectorcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.vectorcraft.png" alt="" wi
- `README.md:576` — \| <img src="https://raw.githubusercontent.com/storytold/filmcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.filmcraft.png" alt="" width=
- `README.md:577` — \| <img src="https://raw.githubusercontent.com/storytold/lightcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.lightcraft.png" alt="" widt
- `README.md:578` — \| <img src="https://raw.githubusercontent.com/storytold/pdfcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.pdfcraft.png" alt="" width="3
- `README.md:579` — \| <img src="https://raw.githubusercontent.com/storytold/effectcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.effectcraft.png" alt="" wi
- `README.md:580` — \| <img src="https://raw.githubusercontent.com/storytold/designcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.designcraft.png" alt="" wi
- `README.md:581` — \| <img src="https://raw.githubusercontent.com/storytold/figcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.figcraft.png" alt="" width="3
- `README.md:582` — \| <img src="https://raw.githubusercontent.com/storytold/wordcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.wordcraft.png" alt="" width=
- `README.md:583` — \| <img src="https://raw.githubusercontent.com/storytold/soundcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.soundcraft.png" alt="" widt
- `README.md:584` — \| <img src="https://raw.githubusercontent.com/storytold/deckcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.deckcraft.png" alt="" width=
- `README.md:585` — \| <img src="https://raw.githubusercontent.com/storytold/cadcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.cadcraft.png" alt="" width="3
- `README.md:586` — \| <img src="https://raw.githubusercontent.com/storytold/gridcraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.gridcraft.png" alt="" width=
- `README.md:587` — \| <img src="https://raw.githubusercontent.com/storytold/texturecraft/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.texturecraft.png" alt="" 
- `README.md:588` — \| <img src="https://raw.githubusercontent.com/storytold/craft-anything/main/assets/app-icon/hicolor/64x64/apps/ai.storyteller.craft-anything.png" alt
- `README.md:591` — And [**ArtCraft**](https://getartcraft.com/) itself, our AI image and video studio for artists who want real control.
- `README.md:610` — <a href="https://getartcraft.com/">getartcraft.com</a> ·
- `README.md:611` — <a href="https://getartcraft.com/apps">The Crafting Apps</a> ·
- `README.md:612` — <a href="https://getartcraft.com/apps/pdfcraft">PdfCraft</a>
- `README.md:633` — <a href="https://getartcraft.com/"><img alt="ArtCraft" src="docs/brand/artcraft-mark.svg" width="28"></a><br>
- `README.md:634` — <sub>Made by the <a href="https://getartcraft.com/">ArtCraft</a> team and community.</sub>
- `crates/automation/tests/it/automation.rs:8090` — ok(&mut a, "link_edit", json!({ "doc": doc, "page": 1, "index": added["index"], "url": "https://pdfcraft.dev" }));
- `crates/automation/tests/it/automation.rs:8092` — assert!(list["links"].as_array().unwrap().iter().any(\|l\| l["url"] == "https://pdfcraft.dev"));
- `crates/engine/src/links.rs:7` — /// The app's name in ArtCraft URLs ('getartcraft.com/apps/{APP}', 'github.com/storytold/{APP}').
- `crates/engine/src/links.rs:11` — pub const WEBSITE: &str = "https://getartcraft.com";
- `crates/engine/src/links.rs:12` — pub const APP_PAGE: &str = "https://getartcraft.com/apps/pdfcraft";
- `docs/brand/LICENSE-brand.txt:15` — by the ArtCraft team and community and to link to getartcraft.com and its community.
- `docs/brand/LICENSE-brand.txt:41` — (https://getartcraft.com/). The permission ends automatically for anyone who breaks these terms.
- `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in:22` — <url type="homepage">https://getartcraft.com/apps/pdfcraft</url>
- `packaging/linux/nfpm.yaml:19` — homepage: https://getartcraft.com/apps/pdfcraft
- `packaging/linux/package.sh:51` — export PDFCRAFT_MAINTAINER="${PDFCRAFT_MAINTAINER:-PdfCraft maintainers <pdfcraft@storyteller.ai>}"
- `packaging/macos/Credits.rtf:8` — {\field{\*\fldinst{HYPERLINK "https://getartcraft.com"}}{\fldrslt getartcraft.com}}\
- `packaging/windows/pdfcraft.wxs:20` — <Property Id="ARPURLINFOABOUT" Value="https://getartcraft.com/apps/pdfcraft" />
- `packaging/windows/pdfcraft.wxs:21` — <Property Id="ARPURLUPDATEINFO" Value="https://getartcraft.com/apps/pdfcraft" />

### Marca ArtCraft (nome, equipe, launcher)

- `.github/workflows/notify-services.yml:20` — ARTCRAFT_SERVICES_DISPATCH_TOKEN: ${{ secrets.ARTCRAFT_SERVICES_DISPATCH_TOKEN }}
- `.github/workflows/release.yml:61` — ARTCRAFT_SERVICES_DISPATCH_TOKEN: ${{ secrets.ARTCRAFT_SERVICES_DISPATCH_TOKEN }}
- `.github/workflows/windows-arm64.yml:33` — install-relative-path: Programs/ArtCraft/PdfCraft
- `AGENTS.md:83` — - Attribution: 'ATTRIBUTION.toml' is the source (one entry per asset, SHA-256 each); 'ATTRIBUTION.md' is generated by 'cargo xtask assets --write'. Th
- `AGENTS.md:85` — - Automation: every feature is a tool in 'crates/automation' ('pdfcraft-cli run' and 'pdfcraft-cli mcp' share the table; see 'crates/automation/README
- `ATTRIBUTION.md:97` — \| 'docs/brand/artcraft-logo-white.png' \| ArtCraft brand: artcraft-logo-white \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team b
- `ATTRIBUTION.md:98` — \| 'docs/brand/artcraft-logo-white.svg' \| ArtCraft brand: artcraft-logo-white \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team b
- `ATTRIBUTION.md:99` — \| 'docs/brand/artcraft-logo.png' \| ArtCraft brand: artcraft-logo \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team brand assets 
- `ATTRIBUTION.md:100` — \| 'docs/brand/artcraft-logo.svg' \| ArtCraft brand: artcraft-logo \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team brand assets 
- `ATTRIBUTION.md:101` — \| 'docs/brand/artcraft-mark-black.png' \| ArtCraft brand: artcraft-mark-black \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team b
- `ATTRIBUTION.md:102` — \| 'docs/brand/artcraft-mark-black.svg' \| ArtCraft brand: artcraft-mark-black \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team b
- `ATTRIBUTION.md:103` — \| 'docs/brand/artcraft-mark.png' \| ArtCraft brand: artcraft-mark \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team brand assets 
- `ATTRIBUTION.md:104` — \| 'docs/brand/artcraft-mark.svg' \| ArtCraft brand: artcraft-mark \| ArtCraft Team \| LicenseRef-Storyteller-Trademark \| ArtCraft Team brand assets 
- `ATTRIBUTION.md:105` — \| 'assets/app-icon/pdfcraft.svg' \| PdfCraft app icon (master vector) \| PdfCraft contributors (drawn by the project owner in ArtCraft) \| MIT OR Apa
- `ATTRIBUTION.md:106` — \| 'assets/app-icon/pdfcraft-small.svg' \| PdfCraft app icon (light vector) \| PdfCraft contributors (drawn by the project owner in ArtCraft) \| MIT O
- `ATTRIBUTION.md:107` — \| 'assets/app-icon/pdfcraft-1024.png' \| PdfCraft app icon, 1024 px on Apple's icon grid \| PdfCraft contributors (drawn by the project owner in ArtC
- `ATTRIBUTION.md:108` — \| 'assets/app-icon/pdfcraft.icns' \| PdfCraft app icon (macOS .icns) \| PdfCraft contributors (drawn by the project owner in ArtCraft) \| MIT OR Apac
- `ATTRIBUTION.md:109` — \| 'assets/app-icon/pdfcraft.ico' \| PdfCraft app icon (Windows .ico, 16-256 px) \| PdfCraft contributors (drawn by the project owner in ArtCraft) \| 
- `ATTRIBUTION.md:116` — \| 'assets/app-icon/hicolor/16x16/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 16 px \| PdfCraft contributors (drawn by the project owner i
- `ATTRIBUTION.md:117` — \| 'assets/app-icon/hicolor/24x24/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 24 px \| PdfCraft contributors (drawn by the project owner i
- `ATTRIBUTION.md:118` — \| 'assets/app-icon/hicolor/32x32/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 32 px \| PdfCraft contributors (drawn by the project owner i
- `ATTRIBUTION.md:119` — \| 'assets/app-icon/hicolor/48x48/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 48 px \| PdfCraft contributors (drawn by the project owner i
- `ATTRIBUTION.md:120` — \| 'assets/app-icon/hicolor/64x64/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 64 px \| PdfCraft contributors (drawn by the project owner i
- `ATTRIBUTION.md:121` — \| 'assets/app-icon/hicolor/128x128/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 128 px \| PdfCraft contributors (drawn by the project owne
- `ATTRIBUTION.md:122` — \| 'assets/app-icon/hicolor/256x256/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 256 px \| PdfCraft contributors (drawn by the project owne
- `ATTRIBUTION.md:123` — \| 'assets/app-icon/hicolor/512x512/apps/ai.storyteller.pdfcraft.png' \| PdfCraft app icon, 512 px \| PdfCraft contributors (drawn by the project owne
- `ATTRIBUTION.md:124` — \| 'assets/app-icon/hicolor/scalable/apps/ai.storyteller.pdfcraft.svg' \| PdfCraft app icon (Linux scalable) \| PdfCraft contributors (drawn by the pr
- `ATTRIBUTION.md:135` — \| 'docs/images/pdfcraft-tools.png' \| PdfCraft screenshot: All tools \| PdfCraft contributors (generated by 'cargo xtask screenshots') \| MIT OR Apac
- `ATTRIBUTION.toml:1510` — path = "docs/brand/artcraft-logo-white.png"
- `ATTRIBUTION.toml:1511` — title = "ArtCraft brand: artcraft-logo-white"
- `ATTRIBUTION.toml:1512` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1513` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1517` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1521` — path = "docs/brand/artcraft-logo-white.svg"
- `ATTRIBUTION.toml:1522` — title = "ArtCraft brand: artcraft-logo-white"
- `ATTRIBUTION.toml:1523` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1524` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1528` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1532` — path = "docs/brand/artcraft-logo.png"
- `ATTRIBUTION.toml:1533` — title = "ArtCraft brand: artcraft-logo"
- `ATTRIBUTION.toml:1534` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1535` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1539` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1543` — path = "docs/brand/artcraft-logo.svg"
- `ATTRIBUTION.toml:1544` — title = "ArtCraft brand: artcraft-logo"
- `ATTRIBUTION.toml:1545` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1546` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1550` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1554` — path = "docs/brand/artcraft-mark-black.png"
- `ATTRIBUTION.toml:1555` — title = "ArtCraft brand: artcraft-mark-black"
- `ATTRIBUTION.toml:1556` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1557` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1561` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1565` — path = "docs/brand/artcraft-mark-black.svg"
- `ATTRIBUTION.toml:1566` — title = "ArtCraft brand: artcraft-mark-black"
- `ATTRIBUTION.toml:1567` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1568` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1572` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1576` — path = "docs/brand/artcraft-mark.png"
- `ATTRIBUTION.toml:1577` — title = "ArtCraft brand: artcraft-mark"
- `ATTRIBUTION.toml:1578` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1579` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1583` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1587` — path = "docs/brand/artcraft-mark.svg"
- `ATTRIBUTION.toml:1588` — title = "ArtCraft brand: artcraft-mark"
- `ATTRIBUTION.toml:1589` — author = "ArtCraft Team"
- `ATTRIBUTION.toml:1590` — source = "ArtCraft Team brand assets (provided by the project owner, 2026-10-01; identical copies in storytold/photocraft)"
- `ATTRIBUTION.toml:1594` — usage = "ArtCraft branding next to the community links (About dialog, Help menu, home screen) and in docs. ArtCraft Team trademark, not open source; m
- `ATTRIBUTION.toml:1600` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1611` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1622` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1633` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1644` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1721` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1732` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1743` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1754` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1765` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1776` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1787` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1798` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1809` — author = "PdfCraft contributors (drawn by the project owner in ArtCraft)"
- `ATTRIBUTION.toml:1935` — usage = "README: tool catalogue. Shows PdfCraft UI, Lucide icons, the showcase PDF built from the [[fetched]] OFL fonts, and the ArtCraft mark (Storyt
- `LICENSE-MIT:3` — Copyright (c) 2026 ArtCraft Team and the PdfCraft contributors
- `NOTICE:2` — Copyright (c) 2026 ArtCraft Team and the PdfCraft contributors.
- `NOTICE:6` — The ArtCraft name, wordmark and logos in docs/brand/ are trademarks of the ArtCraft Team. They are
- `README.md:4` — <source media="(prefers-color-scheme: dark)" srcset="docs/brand/artcraft-logo-white.svg">
- `README.md:5` — <img alt="ArtCraft" src="docs/brand/artcraft-logo.svg" width="200">
- `README.md:52` — > **ArtCraft is a community of artists from all walks of life.** Digital, generative, music,
- `README.md:83` — The ArtCraft name and logos in 'docs/brand/' are trademarks of the ArtCraft Team and are not open source. They may be used only unmodified, and only a
- `README.md:323` — Plain '"args": ["mcp"]' also drives the open PdfCraft window while agents may use it (Preferences › AI Integrations › Let AI agents use this window; w
- `README.md:510` — To install somewhere other than the default 'ArtCraft\PdfCraft' folder, change the folder on the
- `README.md:620` — Copyright (c) 2026 ArtCraft Team and the PdfCraft contributors. Required notices are in [NOTICE](NOTICE).
- `README.md:627` — The ArtCraft name, wordmark and logos in ['docs/brand/'](docs/brand/) are trademarks of the
- `README.md:628` — ArtCraft Team and are not covered by this license. They may be used only unmodified, and only as
- `apps/pdfcraft-cli/src/agents.rs:1` — //! Agents in the open window: the CLI's side of the ArtCraft Launcher's switch.
- `apps/pdfcraft-cli/src/agents.rs:46` — /// The id the ArtCraft Launcher's app list names PdfCraft by (its catalog id).
- `apps/pdfcraft-cli/src/agents.rs:48` — /// The app's name in messages and its default agent folder ('Documents/ArtCraft/Agents/PdfCraft').
- `apps/pdfcraft-cli/src/agents.rs:203` — "description": "The open PdfCraft window: its documents (name, path, page count, dirty), the active document, page and zoom, mode, panels, open dialog
- `apps/pdfcraft-cli/src/agents.rs:292` — "there is no agent folder (Documents/ArtCraft/Agents/PdfCraft could not be made, and none is set in Preferences › AI Integrations)"
- `apps/pdfcraft-cli/src/agents.rs:502` — "{name} needs the open PdfCraft window, and this session works without one: open PdfCraft with AI agents let in (Preferences › AI Integrations › Let A
- `apps/pdfcraft-cli/src/agents.rs:510` — "While PdfCraft's window is open and AI agents may use it (Preferences › AI Integrations › Let AI agents use this window; with the suite's AI-MCP flag
- `apps/pdfcraft-cli/src/main.rs:45` — ArtCraft Launcher › Settings › AI agents), the ui_* tools drive
- `apps/pdfcraft-cli/src/run.rs:243` — "pdfcraft-cli: MCP server on stdio (protocol {}{}); the open PdfCraft window while agents may use it (Preferences › AI Integrations › Let AI agents us
- `apps/pdfcraft-cli/tests/it/mcp_live.rs:2` — //! suite's AI-MCP flag the ArtCraft Launcher's switch, without it PdfCraft's own consent), and
- `apps/pdfcraft/src/main.rs:197` — /// PdfCraft (its own *Let AI agents use this window* setting, or the ArtCraft Launcher's switch with the suite's
- `apps/pdfcraft/src/profile_root.rs:44` — roots.push(base.join("ArtCraft").join("PdfCraft"));
- `assets/app-icon/LICENSE.txt:4` — Original artwork made for this project by the project owner, drawn in ArtCraft and vectorised for
- `assets/app-icon/README.md:22` — **Provenance:** the project owner's original drawing, made in ArtCraft (2880 px, keyed to the palette), then
- `crates/automation/README.md:143` — \| Windows (MSI) \| '%LOCALAPPDATA%\Programs\ArtCraft\PdfCraft\pdfcraft-cli.exe' by default ('C:\Program Files\ArtCraft\PdfCraft\pdfcraft-cli.exe' for
- `crates/automation/README.md:149` — claude mcp add pdfcraft -- "$env:LOCALAPPDATA\Programs\ArtCraft\PdfCraft\pdfcraft-cli.exe" mcp --root <dir>
- `crates/engine/src/commands.rs:472` — c("help.website", "ArtCraft website", HELP, None, Nothing, "open"),
- `crates/engine/src/links.rs:1` — //! Where PdfCraft and the ArtCraft community live on the web. One table, so the Help menu, the
- `crates/engine/src/links.rs:30` — Link { command: "help.website", label: "ArtCraft website", url: WEBSITE, icon: "open" },
- `crates/engine/src/links/tests.rs:114` — fn urls_follow_the_artcraft_scheme() {
- `crates/ui-egui/Cargo.toml:63` — # Agents in the open window ('agents.rs'): the ArtCraft Launcher's switch, the link host and the Agents page.
- `crates/ui-egui/src/agent_settings.rs:29` — /// still refuses them). With the flag the ArtCraft Launcher's switch decides instead. Only a
- `crates/ui-egui/src/agents.rs:4` — //! ArtCraft Launcher's *Settings › AI agents* switch.
- `crates/ui-egui/src/agents.rs:11` — //! or 'Documents/ArtCraft/Agents/PdfCraft' for an empty one. Without a folder of a kind, that kind
- `crates/ui-egui/src/agents.rs:27` — /// The id the ArtCraft Launcher's app list names PdfCraft by (its catalog id).
- `crates/ui-egui/src/agents.rs:29` — /// The app's name in messages and its default agent folder ('Documents/ArtCraft/Agents/PdfCraft').
- `crates/ui-egui/src/brand.rs:1` — //! The ArtCraft mark and wordmarks, drawn from the SVGs in 'docs/brand/' exactly as shipped (AGENTS.md §1.2: the
- `crates/ui-egui/src/brand.rs:8` — const MARK: &[u8] = include_bytes!("../../../docs/brand/artcraft-mark.svg");
- `crates/ui-egui/src/brand.rs:10` — /// The square ArtCraft mark at 'size'.
- `crates/ui-egui/src/brand.rs:12` — let _ = Picture::svg("ArtCraft".to_string(), MARK).extent(size).show(ui);
- `crates/ui-egui/src/control.rs:4` — //! ArtCraft Launcher's AI agents switch lets agents into the window (['crate::agents'], whose
- `crates/ui-egui/src/dialogs/about.rs:8` — /// The ArtCraft mark, unmodified (AGENTS.md §1.2); the framework draws it through its SVG picture.
- `crates/ui-egui/src/dialogs/about.rs:9` — const MARK: &[u8] = include_bytes!("../../../../docs/brand/artcraft-mark.svg");
- `crates/ui-egui/src/dialogs/about.rs:10` — /// The ArtCraft wordmark for a light theme.
- `crates/ui-egui/src/dialogs/about.rs:11` — const LOGO: &[u8] = include_bytes!("../../../../docs/brand/artcraft-logo.svg");
- `crates/ui-egui/src/dialogs/about.rs:12` — /// The ArtCraft wordmark for a dark theme, which the light one would not read on.
- `crates/ui-egui/src/dialogs/about.rs:13` — const LOGO_WHITE: &[u8] = include_bytes!("../../../../docs/brand/artcraft-logo-white.svg");
- `crates/ui-egui/src/dialogs/about.rs:19` — /// What the About tab shows: PdfCraft's name, blurb and version, the ArtCraft brand, and the community links
- `crates/ui-egui/src/dialogs/about.rs:28` — .mark(AboutImage::svg("ArtCraft", MARK))
- `crates/ui-egui/src/dialogs/about.rs:29` — .part_of(AboutImage::svg("ArtCraft", LOGO).dark(LOGO_WHITE))
- `crates/ui-egui/src/dialogs/preferences.rs:97` — /// ArtCraft Launcher's switch decides and the page has none of its own; without it, *Let AI
- `crates/ui-egui/src/dialogs/preferences.rs:651` — let keywords = "agents AI MCP ArtCraft Launcher control port folders";
- `crates/ui-egui/src/home.rs:165` — Stack::new().label(tl!("Join the ArtCraft community")).fill_width().surface(SurfaceKind::Raised).pad(Pad::Regular).show(
- `crates/ui-egui/src/home.rs:171` — let _ = Text::new(tl!("Join the ArtCraft community").to_string()).role(TypeRole::Heading).show(ui);
- `crates/ui-egui/src/lib.rs:742` — /// Agents in the open window, while the ArtCraft Launcher's switch may let them in.
- `crates/ui-egui/tests/it/agents.rs:1` — //! Agents in the open window: the ArtCraft Launcher's switch starts and stops the window's control
- `crates/ui-egui/tests/it/links.rs:25` — let card = h.get_by_role_and_label(egui::accesskit::Role::Group, "Join the ArtCraft community");
- `crates/ui-egui/tests/it/links.rs:33` — assert!(h.query_by_label("Join the ArtCraft community").is_none());
- `crates/ui-egui/tests/it/links.rs:80` — assert!(h.query_by_label("Join the ArtCraft community").is_none());
- `crates/ui-egui/tests/it/links.rs:84` — assert!(h.query_by_label("ArtCraft website").is_none());
- `docs/brand/LICENSE-brand.txt:1` — ArtCraft brand assets: license
- `docs/brand/LICENSE-brand.txt:3` — The ArtCraft name, wordmark and mark (the "ArtCraft Marks"), including every file in this
- `docs/brand/LICENSE-brand.txt:4` — directory in every color, size and format, are owned by the ArtCraft Team. They are trademarks
- `docs/brand/LICENSE-brand.txt:10` — The ArtCraft Team grants a limited, non-exclusive, non-transferable, revocable, royalty-free
- `docs/brand/LICENSE-brand.txt:11` — permission to use the ArtCraft Marks only:
- `docs/brand/LICENSE-brand.txt:24` — - They are used only in the context of PdfCraft, and only to say that the ArtCraft team makes it.
- `docs/brand/LICENSE-brand.txt:25` — They must never suggest that the ArtCraft Team made, sponsors, endorses, certifies or supports
- `docs/brand/LICENSE-brand.txt:27` — - Neither the marks nor the ArtCraft name appear in the name, logo, icon, domain, social media
- `docs/brand/LICENSE-brand.txt:33` — remove the ArtCraft Marks from it (or replace them with your own) and must not call it ArtCraft or
- `docs/brand/LICENSE-brand.txt:34` — present it as an ArtCraft product. You may say, in plain text, that your work is based on PdfCraft by
- `docs/brand/LICENSE-brand.txt:35` — the ArtCraft team. A fork kept only to propose changes back to this repository may keep the marks
- `docs/brand/LICENSE-brand.txt:40` — Any use not expressly permitted here needs prior written permission from the ArtCraft Team
- `docs/brand/artcraft-logo-white.svg:1` — <svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 1038.05 108" role="img" aria-label="ArtCraft">
- `docs/brand/artcraft-logo-white.svg:2` — <title>ArtCraft</title>
- `docs/brand/artcraft-logo.svg:1` — <svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 1038.05 108" role="img" aria-label="ArtCraft">
- `docs/brand/artcraft-logo.svg:2` — <title>ArtCraft</title>
- `docs/brand/artcraft-mark-black.svg:1` — <svg xmlns="http://www.w3.org/2000/svg" viewBox="-10 -19.42 136.34 136.34" role="img" aria-label="ArtCraft">
- `docs/brand/artcraft-mark-black.svg:2` — <title>ArtCraft</title>
- `docs/brand/artcraft-mark.svg:1` — <svg xmlns="http://www.w3.org/2000/svg" viewBox="-10 -19.42 136.34 136.34" role="img" aria-label="ArtCraft">
- `docs/brand/artcraft-mark.svg:2` — <title>ArtCraft</title>
- `docs/development.md:214` — - The ArtCraft name, wordmark and logos in 'docs/brand/' are trademarks of the ArtCraft Team, not open
- `docs/mcp.md:67` — port; 0 is any free port. With the suite's 'AI-MCP' flag on ('ArtCraft/flags.toml' or
- `docs/mcp.md:69` — ArtCraft Launcher's *Settings › AI agents* instead.
- `docs/mcp.md:175` — ('ArtCraft/flags.toml' or 'CRAFT_FLAGS'), the ArtCraft Launcher's *Settings › AI agents* switch
- `docs/mcp.md:195` — 'Documents/ArtCraft/Agents/PdfCraft', made when first used. Every file an
- `docs/releasing.md:127` — '%LOCALAPPDATA%\Programs\ArtCraft\PdfCraft', per-machine into 'Program Files\ArtCraft\PdfCraft' ('Program Files (x86)' for the 32-bit build),
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml:22` — - --filesystem=xdg-data/ArtCraft/versions:ro
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:23` — - --filesystem=xdg-data/ArtCraft/versions:ro
- `packaging/linux/nightly-launch.sh:12` — # The ArtCraft Launcher passes its own profile and per-install root; the app validates the pair.
- `packaging/macos/package.sh:120` — # The CLI too, beside the app: the ArtCraft Launcher finds 'pdfcraft-cli' next to the app's
- `packaging/nightly-launcher-tests.py:133` — # The ArtCraft Launcher starts the tar's entry point with its own profile pair and per-install
- `packaging/windows/INSTALLATION.md:3` — New installations default to the current account under 'Programs\ArtCraft\<App>'.
- `packaging/windows/check-install-policy.ps1:58` — if ($dirs['INSTALLFOLDER'][0] -ne 'CraftSuiteFolder' -or $dirs['CraftSuiteFolder'][1] -ne 'ArtCraft' -or
- `packaging/windows/check-install-policy.ps1:60` — throw 'Launcher new-install folder must be under the per-user ArtCraft suite root.'
- `packaging/windows/check-install-policy.ps1:79` — Write-Output 'PASS ArtCraft Launcher: per-user scope, suite folder, remembered/custom paths and existing registration. No installation performed.'
- `packaging/windows/check-install-policy.ps1:91` — $directories['CraftSuiteFolder'][1] -ne 'ArtCraft') { throw 'Expected the app under the ArtCraft suite folder.' }
- `packaging/windows/check-install-policy.ps1:164` — $machineFolder = (Join-Path $machineRoot "ArtCraft\$($policy.name)") + '\'
- `packaging/windows/check-install-policy.ps1:174` — $wanted = if ($scope -eq '1') { $machineFolder } else { (Join-Path $env:LOCALAPPDATA "Programs\ArtCraft\$($policy.name)") + '\' }
- `packaging/windows/install-policy.wxi:34` — <SetProperty Id="INSTALLFOLDER" Action="CraftDefaultMachineFolder" Value="[%ProgramFiles(x86)]\ArtCraft\PdfCraft\" After="CraftRestoreUserFolder" Sequ
- `packaging/windows/install-policy.wxi:35` — <SetProperty Id="INSTALLFOLDER" Action="CraftDefaultMachineFolder32" Value="[%ProgramFiles]\ArtCraft\PdfCraft\" After="CraftDefaultMachineFolder" Sequ
- `packaging/windows/install-policy.wxi:36` — <SetProperty Id="INSTALLFOLDER" Action="CraftDefaultUserFolder" Value="[LocalAppDataFolder]Programs\ArtCraft\PdfCraft\" After="CraftDefaultMachineFold
- `packaging/windows/install-policy.wxi:38` — <SetProperty Id="INSTALLFOLDER" Action="CraftDefaultMachineFolder" Value="[%ProgramW6432]\ArtCraft\PdfCraft\" After="CraftRestoreUserFolder" Sequence=
- `packaging/windows/install-policy.wxi:39` — <SetProperty Id="INSTALLFOLDER" Action="CraftDefaultUserFolder" Value="[LocalAppDataFolder]Programs\ArtCraft\PdfCraft\" After="CraftDefaultMachineFold
- `packaging/windows/install-policy.wxi:49` — <Control Id="Info" Type="Text" X="20" Y="50" Width="330" Height="30" Text="{\CraftScopeText}An update keeps the existing folder. New copies use the Ar
- `packaging/windows/pdfcraft.wxs:69` — <Directory Id="CraftSuiteFolder" Name="ArtCraft">
- `xtask/src/assets.rs:40` — /// Storyteller's own brand marks (the ArtCraft name and logos): shipped in the app and docs, but
- `xtask/src/assets.rs:572` — ("docs/brand/artcraft-mark.svg", "logo", true),
- `xtask/src/assets.rs:573` — ("docs/brand/artcraft-mark.svg", "icon", false),
- `xtask/src/screenshots.rs:110` — // The home screen shows the ArtCraft mark: say so (it is a Storyteller trademark, not open
- `xtask/src/screenshots.rs:117` — "Shows PdfCraft UI, Lucide icons, the showcase PDF built from the [[fetched]] OFL fonts, and the ArtCraft mark (Storyteller trademark from docs/brand/
- arquivo: `docs/brand/artcraft-logo-white.png`
- arquivo: `docs/brand/artcraft-logo-white.svg`
- arquivo: `docs/brand/artcraft-logo.png`
- arquivo: `docs/brand/artcraft-logo.svg`
- arquivo: `docs/brand/artcraft-mark-black.png`
- arquivo: `docs/brand/artcraft-mark-black.svg`
- arquivo: `docs/brand/artcraft-mark.png`
- arquivo: `docs/brand/artcraft-mark.svg`

### Empresa Storyteller / IDs ai.storyteller.*

- `ATTRIBUTION.toml:1514` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1525` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1536` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1547` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1558` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1569` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1580` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1591` — licence = "LicenseRef-Storyteller-Trademark"
- `ATTRIBUTION.toml:1719` — path = "assets/app-icon/hicolor/16x16/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1726` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `ATTRIBUTION.toml:1730` — path = "assets/app-icon/hicolor/24x24/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1737` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `ATTRIBUTION.toml:1741` — path = "assets/app-icon/hicolor/32x32/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1748` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `ATTRIBUTION.toml:1752` — path = "assets/app-icon/hicolor/48x48/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1759` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `ATTRIBUTION.toml:1763` — path = "assets/app-icon/hicolor/64x64/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1770` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `ATTRIBUTION.toml:1774` — path = "assets/app-icon/hicolor/128x128/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1781` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `ATTRIBUTION.toml:1785` — path = "assets/app-icon/hicolor/256x256/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1792` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop); runtime window icon on Windows and Linux (apps/pdfcraft/src/main.
- `ATTRIBUTION.toml:1796` — path = "assets/app-icon/hicolor/512x512/apps/ai.storyteller.pdfcraft.png"
- `ATTRIBUTION.toml:1803` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `ATTRIBUTION.toml:1807` — path = "assets/app-icon/hicolor/scalable/apps/ai.storyteller.pdfcraft.svg"
- `ATTRIBUTION.toml:1814` — usage = "Linux hicolor theme icon (packaging/linux/ai.storyteller.pdfcraft.desktop)"
- `README.md:12` — <img src="assets/app-icon/hicolor/256x256/apps/ai.storyteller.pdfcraft.png" width="128" height="128" alt="PdfCraft icon: an engraved lion on a red til
- `ROADMAP.md:827` — - **2026-10-07 (session 16):** PrintCraft is renamed PdfCraft: repo 'storytold/pdfcraft', crates and binaries 'pdfcraft*', bundle id 'ai.storyteller.p
- `apps/pdfcraft/src/main.rs:65` — const APP_ID: &str = "ai.storyteller.pdfcraft";
- `apps/pdfcraft/src/main.rs:66` — const NIGHTLY_APP_ID: &str = "ai.storyteller.pdfcraft.nightly";
- `apps/pdfcraft/src/main.rs:73` — const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/app-icon/hicolor/256x256/apps/ai.storyteller.pdfcraft.png");
- `apps/pdfcraft/src/main.rs:547` — // Wayland app id: matches packaging/linux/ai.storyteller.pdfcraft.desktop (or .nightly).
- `apps/pdfcraft/src/profile_root.rs:8` — pub const NIGHTLY_FLATPAK_ID: &str = "ai.storyteller.pdfcraft.nightly";
- `apps/pdfcraft/src/profile_root.rs:11` — const STABLE_APP_ID: &str = "ai.storyteller.pdfcraft";
- `apps/pdfcraft/src/profile_root.rs:53` — roots.push(home.join(".var/app/ai.storyteller.pdfcraft"));
- `apps/pdfcraft/src/profile_root.rs:62` — roots.push(library.join("Preferences/ai.storyteller.pdfcraft.plist"));
- `apps/pdfcraft/src/profile_root.rs:63` — roots.push(library.join("Saved Application State/ai.storyteller.pdfcraft.savedState"));
- `apps/pdfcraft/src/profile_root.rs:116` — assert_eq!(spec.stable_package_id, "ai.storyteller.pdfcraft");
- `apps/pdfcraft/src/tests.rs:548` — let entry = include_str!("../../../packaging/linux/ai.storyteller.pdfcraft.desktop");
- `apps/pdfcraft/src/tests.rs:562` — for manifest in ["ai.storyteller.pdfcraft.yml", "ai.storyteller.pdfcraft.bundle.yml"] {
- `apps/pdfcraft/tests/winit_startup_token.rs:36` — let desktop = std::fs::read_to_string(root.join("packaging/linux/ai.storyteller.pdfcraft.desktop")).unwrap();
- `assets/app-icon/README.md:37` — \| 'hicolor/<n>x<n>/apps/ai.storyteller.pdfcraft.png' \| Linux hicolor theme, 16–512 px; the 256 px one is the runtime icon on Windows and Linux \|
- `assets/app-icon/README.md:38` — \| 'hicolor/scalable/apps/ai.storyteller.pdfcraft.svg' \| Linux scalable icon (copy of the master) \|
- `assets/app-icon/README.md:41` — Wayland app id 'ai.storyteller.pdfcraft'; 'packaging/linux/ai.storyteller.pdfcraft.desktop' names the
- `crates/ui-egui/src/lib.rs:16` — icon_png: Some(include_bytes!("../../../assets/app-icon/hicolor/128x128/apps/ai.storyteller.pdfcraft.png")),
- `crates/ui-egui/src/platform/macos_association.rs:10` — const BUNDLE_ID: &str = "ai.storyteller.pdfcraft";
- `crates/ui-egui/tests/flatpak_updates.rs:17` — include_str!("../../../packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml"),
- `crates/ui-egui/tests/flatpak_updates.rs:18` — include_str!("../../../packaging/linux/flatpak/ai.storyteller.pdfcraft.yml"),
- `docs/development.md:176` — \| 'PDFCRAFT_BUILD_DATE' \| Build time: the UTC build date ('YYYY-MM-DD'), read by the app crates ('option_env!') and shown as 'built <date>' in About
- `docs/releasing.md:9` — ids stay lowercase ('pdfcraft-<version>-<platform>-<arch>.<ext>', 'ai.storyteller.pdfcraft').
- `docs/releasing.md:91` — and assembles 'PdfCraft.app' from 'Info.plist.in' (bundle id 'ai.storyteller.pdfcraft', macOS 11+,
- `docs/releasing.md:215` — 'packaging/linux/flatpak-bundle.sh' and 'flatpak/ai.storyteller.pdfcraft.bundle.yml' (no Rust build;
- `docs/releasing.md:217` — 'flatpak/ai.storyteller.pdfcraft.yml' is the from-source manifest for a later Flathub submission;
- `packaging/freebsd/package.sh:14` — APP_ID=ai.storyteller.pdfcraft
- `packaging/icons.sh:15` — ID="ai.storyteller.pdfcraft"
- `packaging/linux/ai.storyteller.pdfcraft.desktop:8` — Icon=ai.storyteller.pdfcraft
- `packaging/linux/ai.storyteller.pdfcraft.desktop:11` — StartupWMClass=ai.storyteller.pdfcraft
- `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in:5` — <id>ai.storyteller.pdfcraft</id>
- `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in:10` — <developer id="ai.storyteller">
- `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in:19` — <launchable type="desktop-id">ai.storyteller.pdfcraft.desktop</launchable>
- `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in:20` — <icon type="stock">ai.storyteller.pdfcraft</icon>
- `packaging/linux/flatpak-bundle.sh:14` — # Manifest: packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml.
- `packaging/linux/flatpak-bundle.sh:19` — APP_ID=ai.storyteller.pdfcraft
- `packaging/linux/flatpak-bundle.sh:73` — profile_base="${XDG_DATA_HOME:-${HOME:?HOME is required}/.var/app/ai.storyteller.pdfcraft.nightly/data}"
- `packaging/linux/flatpak-bundle.sh:80` — -e 's\|^StartupWMClass=.*\|StartupWMClass=ai.storyteller.pdfcraft.nightly\|' \
- `packaging/linux/flatpak-bundle.sh:96` — sed -e "s\|ai\.storyteller\.pdfcraft\|$FLATPAK_ID\|g" \
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml:12` — # ai.storyteller.pdfcraft.yml (same directory) is the from-source manifest for Flathub. Keep
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml:14` — id: ai.storyteller.pdfcraft
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml:116` — - install -Dm644 share/applications/ai.storyteller.pdfcraft.desktop /app/share/applications/ai.storyteller.pdfcraft.desktop
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml:117` — - install -Dm644 share/mime/packages/ai.storyteller.pdfcraft.xml /app/share/mime/packages/ai.storyteller.pdfcraft.xml
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml:119` — - install -Dm644 share/metainfo/ai.storyteller.pdfcraft.metainfo.xml /app/share/metainfo/ai.storyteller.pdfcraft.metainfo.xml
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:7` — #   flatpak-builder --user --install --force-clean build-flatpak packaging/linux/flatpak/ai.storyteller.pdfcraft.yml
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:8` — #   flatpak run ai.storyteller.pdfcraft
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:11` — # The single-file .flatpak attached to each release comes from ai.storyteller.pdfcraft.bundle.yml,
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:13` — id: ai.storyteller.pdfcraft
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:115` — - install -Dm644 packaging/linux/ai.storyteller.pdfcraft.desktop /app/share/applications/ai.storyteller.pdfcraft.desktop
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:116` — - install -Dm644 packaging/linux/ai.storyteller.pdfcraft.mime.xml /app/share/mime/packages/ai.storyteller.pdfcraft.xml
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml:122` — packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in > /app/share/metainfo/ai.storyteller.pdfcraft.metainfo.xml
- `packaging/linux/nightly-arch-tar.sh:19` — # side-by-side with stable ai.storyteller.pdfcraft without file conflicts on /usr/share/pdfcraft.
- `packaging/linux/nightly-launch.sh:9` — profile_root="${XDG_DATA_HOME:-$HOME/.local/share}/ai.storyteller.pdfcraft.nightly"
- `packaging/linux/package.sh:29` — APP_ID=ai.storyteller.pdfcraft
- `packaging/linux/package.sh:85` — sed -e 's\|^StartupWMClass=.*\|StartupWMClass=ai.storyteller.pdfcraft.nightly\|' \
- `packaging/macos/Info.plist.in:58` — <string>ai.storyteller.pdfcraft</string>
- `packaging/macos/nightly-lib.sh:7` — MAC_NIGHTLY_ID='ai.storyteller.pdfcraft.nightly'
- `packaging/macos/nightly_plist.py:20` — IDENTIFIER = "ai.storyteller.pdfcraft.nightly"
- `packaging/macos/nightly_plist_tests.py:44` — self.assertEqual(rendered["CFBundleIdentifier"], "ai.storyteller.pdfcraft.nightly")
- `packaging/macos/nightly_sign_tests.py:106` — sys.stderr.write("Executable=%s\nIdentifier=ai.storyteller.pdfcraft.nightly\n"
- `packaging/macos/nightly_sign_tests.py:260` — DETAILS = (f"Identifier=ai.storyteller.pdfcraft.nightly\nCodeDirectory v=20500 size=1 flags=0x10000(runtime) hashes=1\n"
- `packaging/macos/nightly_sign_tests.py:278` — DETAILS.replace("ai.storyteller.pdfcraft.nightly", "ai.storyteller.pdfcraft"),
- `packaging/macos/nightly_sign_tests.py:279` — DETAILS.replace("ai.storyteller.pdfcraft.nightly", "aiXstorytellerXpdfcraftXnightly")):
- `packaging/macos/package.sh:141` — sign --options runtime --identifier ai.storyteller.pdfcraft-cli "$APP/Contents/MacOS/pdfcraft-cli"
- `packaging/nightly-launcher-tests.py:23` — TEMPLATE_IDENTITY = "ai.storyteller.pdfcraft.nightly"
- `packaging/nightly-launcher-tests.py:108` — self.assertIn('}/ai.storyteller.pdfcraft.nightly"', launcher.read_text(encoding="utf-8"))
- `packaging/nightly-launcher-tests.py:232` — sandbox = self.home / ".var/app/ai.storyteller.pdfcraft.nightly/data"
- `packaging/nightly-launcher-tests.py:234` — self.assert_starts_the_profile(generated, fallback=(".var", "app", "ai.storyteller.pdfcraft.nightly", "data"))
- `packaging/windows/nightly-package-tests.ps1:7` — Assert ($spec.AppId -eq 'ai.storyteller.pdfcraft.nightly-v1') 'nightly identity is not distinct'
- `packaging/windows/nightly.ps1:22` — AppId = 'ai.storyteller.pdfcraft.nightly-v1'
- `xtask/src/assets.rs:43` — pub const BRAND_LICENCE: &str = "LicenseRef-Storyteller-Trademark";
- `xtask/src/assets.rs:576` — let mut a = asset(path, "Storyteller", kind, BRAND_LICENCE);
- `xtask/src/gates.rs:662` — assert!(read("packaging/macos/Info.plist.in").contains("<string>ai.storyteller.pdfcraft</string>"), "bundle id");
- `xtask/src/gates.rs:664` — assert!(main.contains(r#"const APP_ID: &str = "ai.storyteller.pdfcraft""#), "APP_ID drifted from the bundle id");
- `xtask/src/macos_integration.rs:332` — <key>CFBundleIdentifier</key><string>ai.storyteller.pdfcraft</string>
- `xtask/src/macos_integration.rs:340` — assert_eq!(plist_value(plist, "CFBundleIdentifier").as_deref(), Some("ai.storyteller.pdfcraft"));
- arquivo: `assets/app-icon/hicolor/128x128/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/16x16/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/24x24/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/256x256/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/32x32/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/48x48/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/512x512/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/64x64/apps/ai.storyteller.pdfcraft.png`
- arquivo: `assets/app-icon/hicolor/scalable/apps/ai.storyteller.pdfcraft.svg`
- arquivo: `packaging/linux/ai.storyteller.pdfcraft.desktop`
- arquivo: `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in`
- arquivo: `packaging/linux/ai.storyteller.pdfcraft.mime.xml`
- arquivo: `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml`
- arquivo: `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml`

### Outros apps da suíte antiga

- `Cargo.lock:2209` — "vectorcraft-geom",
- `Cargo.lock:2210` — "vectorcraft-pathops",
- `Cargo.lock:9611` — name = "vectorcraft-geom"
- `Cargo.lock:9621` — name = "vectorcraft-pathops"
- `Cargo.lock:9628` — "vectorcraft-geom",
- `ROADMAP.md:705` — - **2026-10-11 (M14, absolute interface sizes):** A chosen Interface size is now absolute, as PhotoCraft's UI Scale is: "100%" is one screen pixel per
- `ROADMAP.md:743` — - **2026-10-10 (progress docs, gate consistency check):** Re-judged the convert-and-share row with the rule applied across all Crafting Apps (a workfl
- `ROADMAP.md:819` — - **2026-10-08 (M14, Simplified Chinese):** Added 208 translations, bringing the catalog from 1,625 to 1,833 entries. PhotoCraft-style coverage checks
- `ROADMAP.md:826` — - **2026-10-07 (localization):** The interface translates through the same system as PhotoCraft: one TSV catalog per language ('crates/ui-egui/src/i18
- `apps/pdfcraft-cli/src/main.rs:120` — // 'str', so it is a usage error (photocraft#1108).
- `apps/pdfcraft-cli/src/options.rs:43` — /// used to write the PDF to a file called '--password' and exit 0 (photocraft#6944).
- `apps/pdfcraft-cli/tests/it/options.rs:31` — /// photocraft#6944: an option took the next token whatever it was, so a line with a value missing
- `apps/pdfcraft-cli/tests/it/options.rs:99` — /// photocraft#1108: an argument that is not UTF-8 panicked in 'std::env::args' ("called
- `apps/pdfcraft-web/src/api.rs:12` — //! ('?control'), as FigCraft's is. A call that gets no reply in 'REPLY_DEADLINE' is withdrawn through
- `apps/pdfcraft/Cargo.toml:39` — # behind a safe API. Same version as PhotoCraft. Pinned exactly: review the diff before bumping.
- `apps/pdfcraft/src/apple_events.rs:8` — //! workspace forbids. The audited 'fmv-macos-events' crate (also used by PhotoCraft) wraps exactly
- `crates/automation/README.md:184` — Following FilmCraft's MCP conventions, 'command_list {doc?, filter?, enabled_only?}' keeps its
- `crates/automation/src/file_access.rs:4` — //! files an agent's tools reach, with the names and wording VectorCraft uses. ['AutomationRoots']
- `crates/automation/tests/it/automation_roots.rs:4` — //! link) are refused with the wording VectorCraft uses, nothing is read into the result and
- `crates/ui-egui/src/agent_settings.rs:20` — /// name PhotoCraft saves its own under.
- `crates/ui-egui/src/dialogs/preferences.rs:99` — /// (['crate::agents::AgentPrefs::connect_agents'], off by default, as in PhotoCraft) above
- `crates/ui-egui/src/i18n.rs:491` — // Per thread, as in PhotoCraft: independent app and test threads (kittest harnesses run in
- `crates/ui-egui/src/platform/ui_scale.rs:4` — //! small and showing their pixels on a 1× display. A chosen size is absolute, as PhotoCraft's
- `deny.toml:49` — # The framework crates reach vectorcraft (craft-svg's geometry and path ops) from the same
- `docs/mcp.md:118` — The two flags (VectorCraft, PhotoCraft and the other Craft apps take the same ones, so one client
- `packaging/macos/dmg/generate.py:72` — # keeps the file small (RGB was ~230 KB; repository assets must stay small). As PhotoCraft's.
- `packaging/windows/check-install-policy.ps1:270` — if ($policy.id -in 'deckcraft','filmcraft','soundcraft') {
- `parity/acrobat-features.toml:10320` — notes = "Shortcut modifiers and key names use a dedicated catalog context across toolbar, menus, palette, Help and tooltips, with English fallback and
- `xtask/src/layers.rs:4` — //! 'from_metadata' builds that model from 'cargo metadata'. (Structure shared with PhotoCraft.)

### Nome do app PdfCraft: ocorrências por pasta

- `crates`: 12879 linhas
- `packaging`: 728 linhas
- `apps`: 566 linhas
- `docs`: 369 linhas
- `Cargo.lock`: 185 linhas
- `xtask`: 169 linhas
- `vendor`: 116 linhas
- `ATTRIBUTION.toml`: 111 linhas
- `README.md`: 98 linhas
- `assets`: 64 linhas
- `parity`: 64 linhas
- `ROADMAP.md`: 44 linhas
- `Cargo.toml`: 41 linhas
- `ATTRIBUTION.md`: 26 linhas
- `.github`: 19 linhas
- `tests`: 4 linhas
- `deny.toml`: 3 linhas
- `.cargo`: 2 linhas
- `NOTICE`: 2 linhas
- `.config`: 1 linhas
- `AGENTS.md`: 1 linhas

### Organização storytold: ocorrências por arquivo

- `Cargo.lock`: 112
- `Cargo.toml`: 59
- `docs/integration-20261030.md`: 27
- `docs/research/pdf-workflows/workflow-reference.md`: 21
- `docs/gaps.md`: 20
- `packaging/nightly-release-tests.py`: 14
- `docs/research/pdf-workflows/interaction-evidence.md`: 10
- `vendor/README.md`: 10
- `AGENTS.md`: 9
- `README.md`: 9
- `docs/egui-037-migration-plan.md`: 9
- `deny.toml`: 7
- `.github/nightly-signing-policy.json`: 6
- `.github/workflows/nightly-dispatch.yml`: 5
- `ATTRIBUTION.toml`: 5
- `ROADMAP.md`: 5
- `apps/pdfcraft-web/Cargo.toml`: 4
- `docs/releasing.md`: 4
- `.github/workflows/ci.yml`: 3
- `ATTRIBUTION.md`: 3
- `docs/localization-parity.md`: 3
- `docs/localization.md`: 3
- `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in`: 3
- `packaging/linux/flatpak-oci.sh`: 3
- `.github/workflows/nightly-sign.yml`: 2
- `.github/workflows/nightly.yml`: 2
- `.github/workflows/release.yml`: 2
- `NOTICE`: 2
- `crates/export/src/as_word.rs`: 2
- `crates/export/src/tests.rs`: 2
- `crates/print/README.md`: 2
- `crates/print/src/tests.rs`: 2
- `docs/development.md`: 2
- `docs/windows-printing.md`: 2
- `packaging/web/README.md`: 2
- `sonar-project.properties`: 2
- `.github/actionlint.yaml`: 1
- `.github/workflows/cache-prune.yml`: 1
- `.github/workflows/freebsd.yml`: 1
- `.github/workflows/house-rules.yml`: 1
- `.github/workflows/nightly-macos.yml`: 1
- `.github/workflows/nix.yml`: 1
- `.github/workflows/notify-services.yml`: 1
- `.github/workflows/packaging-lint.yml`: 1
- `.github/workflows/sonarcloud.yml`: 1
- `.github/workflows/windows-arm64.yml`: 1
- `apps/pdfcraft-web/src/api.rs`: 1
- `apps/pdfcraft-web/src/main.rs`: 1
- `apps/pdfcraft/src/tests.rs`: 1
- `apps/pdfcraft/src/window_frame.rs`: 1
- `contributors/contributors.json`: 1
- `crates/engine/src/links.rs`: 1
- `crates/engine/src/links/tests.rs`: 1
- `crates/export/Cargo.toml`: 1
- `crates/export/src/as_docx.rs`: 1
- `crates/export/src/as_rtf.rs`: 1
- `crates/fonts/README.md`: 1
- `crates/fonts/src/craft.rs`: 1
- `crates/preflight/Cargo.toml`: 1
- `crates/print/Cargo.toml`: 1
- `crates/print/src/spool.rs`: 1
- `crates/render/examples/page_timing.rs`: 1
- `crates/render/examples/synth_sheet.rs`: 1
- `crates/render/src/raster/tests.rs`: 1
- `crates/sign/Cargo.toml`: 1
- `crates/ui-egui/build.rs`: 1
- `crates/ui-egui/src/i18n.rs`: 1
- `crates/ui-egui/src/platform/updates.rs`: 1
- `crates/ui-egui/tests/it/updates.rs`: 1
- `crates/xfa/Cargo.toml`: 1
- `crates/xfdf/Cargo.toml`: 1
- `crates/xfdf/src/tests.rs`: 1
- `crates/xfdf/src/xfdf.rs`: 1
- `docs/editing-existing-text.md`: 1
- `docs/research/pdf-workflows/README.md`: 1
- `docs/target-app-parity.md`: 1
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.bundle.yml`: 1
- `packaging/linux/flatpak/ai.storyteller.pdfcraft.yml`: 1
- `packaging/linux/package.sh`: 1
- `packaging/macos/dmg/README.md`: 1
- `packaging/windows/sign.ps1`: 1
- `parity/acrobat-features.toml`: 1
- `vendor/winit/src/platform_impl/windows/event_loop.rs`: 1
- `xtask/src/assets.rs`: 1
- `xtask/src/pdf_deps.rs`: 1
