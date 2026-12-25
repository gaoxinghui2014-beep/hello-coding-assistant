<!-- source: README.md sha256:b8cec4430b6b -->
<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../brand/wordmark-inverted.svg">
  <img src="../../brand/wordmark.svg" alt="Coding Assistant" width="320">
</picture>

**Coding Assistant to otwartoźródłowy agent programistyczny napisany w języku Rust, z którego możesz korzystać w aplikacji desktopowej lub w terminalu. Działa z dowolnym modelem, potrafi podzielić jedno zadanie między kilku agentów, a każdą linijkę agenta możesz przeczytać.**

Pobierz [aplikację desktopową](https://coding-assistant.net/install#desktop) dla macOS (Apple silicon lub Intel) albo Linuxa x64 lub zainstaluj aplikację terminalową na macOS albo Linuxie tym poleceniem (w Windows użyj winget; zobacz [Instalacja](#instalacja)):

```bash
curl -fsSL https://coding-assistant.net/install.sh | sh
```

[![Latest release](https://img.shields.io/github/v/release/coding-assistant-hq/CodingAssistant?label=release)](https://github.com/coding-assistant-hq/CodingAssistant/releases/latest)
[![CI](https://github.com/coding-assistant-hq/CodingAssistant/actions/workflows/ci.yml/badge.svg)](https://github.com/coding-assistant-hq/CodingAssistant/actions/workflows/ci.yml)
[![Built With Ratatui](https://ratatui.rs/built-with-ratatui/badge.svg)](https://ratatui.rs/)
[![crates.io](https://img.shields.io/crates/v/coding-assistant-cli?label=crates.io)](https://crates.io/crates/coding-assistant-cli)
[![npm](https://img.shields.io/npm/v/coding-assistant?label=npm)](https://www.npmjs.com/package/coding-assistant)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](../../LICENSE)
[![Discord](https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/37gfS3ksug)

[Strona](https://coding-assistant.net) · [Dokumentacja](../README.md) · [Lista zmian](../../CHANGELOG.md) · [Współtworzenie](../../CONTRIBUTING.md)

[English](../../README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja-JP.md) · [Tiếng Việt](README.vi.md) · [Bahasa Indonesia](README.id.md) · [한국어](README.ko-KR.md) · [Español](README.es-419.md) · [Português](README.pt-BR.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [繁體中文](README.zh-TW.md) · [हिन्दी](README.hi.md) · [Türkçe](README.tr.md) · [Italiano](README.it.md) · [العربية](README.ar.md) · [Català](README.ca.md)

<img src="../../web/public/coding-assistant-tui-latest.png" width="760" alt="Coding Assistant v0.10.5 w terminalu po rzeczywistym zadaniu na StepFun (step-5): edytował ls.py, poczekał na zatwierdzenie przed uruchomieniem python3 -m unittest -v test_ls.py, uruchomił 2 przechodzące testy i zwrócił wynik.">

<sub>Rzeczywista sesja w opublikowanym Coding Assistant v0.10.5 (fbfb04730783) z modelem step-5 w StepFun w trybie Accept Edits.</sub>

</div>

## Instalacja

### Aplikacja desktopowa

Coding Assistant Desktop jest dostępny jako podpisany i notaryzowany obraz dysku dla macOS (Apple silicon lub Intel) oraz jako pakiet apt lub AppImage dla Linuxa x64. Pobierz go z [coding-assistant.net/install](https://coding-assistant.net/install#desktop). Zawiera własny silnik, więc nie potrzebuje aplikacji terminalowej i nie dodaje polecenia `coding-assistant` do twojego terminala. Coding Assistant Desktop nie ma wersji do pobrania dla Windows. W systemie Windows zainstaluj aplikację terminalową.

### Aplikacja terminalowa

Powyższy skrypt instaluje zweryfikowane sumą kontrolną `coding-assistant` oraz krótki alias `ca` w `~/.local/bin` na macOS i Linuxie. Jeśli powłoka zgłasza `command not found`, dodaj `~/.local/bin` do `PATH` ([szczegóły](../INSTALL.md#put-it-on-your-path)). Aktualizacja w miejscu: `coding-assistant update`.

```bash
winget install --id HunterBown.Coding Assistant --exact --source winget  # Windows x64
npm install -g coding-assistant                                          # wraps the same release binaries
cargo install coding-assistant-cli --locked                              # builds from source; can trail GitHub Releases
```

Gotowe binaria są dostępne dla Linuxa, macOS i Windows (x64 oraz arm64). Scoop, Nix, Homebrew na Linuxie, Android/Termux (wersja poglądowa) oraz ręczne pobieranie opisano w [docs/INSTALL.md](../INSTALL.md); obrazy kontenerów w [docs/DOCKER.md](../DOCKER.md). Korzystaj z jednej metody instalacji na komputer, aby dwie binaria nie przesłaniały się w `PATH`.

## Szybki start

W aplikacji desktopowej wybierz folder, w którym chcesz pracować, wybierz Trust folder, gdy Coding Assistant zapyta, czy może pracować z plikami w tym folderze, połącz dostawcę modeli za pomocą jego klucza API lub wybierz Ollama działającą na twoim komputerze, a następnie wpisz zadanie w polu wiadomości ([każdy krok](../INSTALL.md#desktop-app-first-run)).

W terminalu:

1. Zrób commit lub stash bieżącej pracy, a następnie uruchom `coding-assistant` w katalogu głównym repozytorium git.
2. Uruchom `/provider` (lub naciśnij `F3`), aby wybrać dostawcę, wkleić klucz API i wybrać model. Domyślnie używany jest DeepSeek; jeśli nie skonfigurowano klucza, a lokalny serwer Ollama odpowiada, Coding Assistant zaproponuje jego modele przy pierwszej wiadomości.
3. Podaj zadanie:

```text
Fix the failing tests and explain what changed.
```

Polecenia tylko do odczytu uruchamiają się od razu, z wyjątkiem trybu Ask, który pyta przed każdym poleceniem. Polecenia powłoki wprowadzające zmiany pytają o zgodę: `y` uruchamia raz, `a` zezwala na pasujące polecenia do końca sesji, a `n` odmawia. Użyj `/undo`, aby cofnąć ostatnią turę i jej zmiany w plikach, lub `/help`, aby wyświetlić polecenia i skróty klawiszowe.

## Możliwości

- **Ponad 50 wbudowanych dostawców i modele lokalne:** Anthropic, OpenAI, DeepSeek (domyślnie `deepseek-flash` / V4.1 Flash; [szczegóły](../PROVIDERS.md#deepseek-v41-flash)), Google, Mistral, Moonshot, OpenRouter, xAI, dowolny punkt końcowy zgodny z OpenAI oraz lokalne środowiska przez Ollama, vLLM lub SGLang. Przełączaj modele w trakcie sesji poleceniem `/model`, kieruj tury automatycznie przez `/model auto` (`/router`) i sprawdzaj opóźnienia oraz koszty przez `/turn inspect`. Zobacz [Dostawcy](../PROVIDERS.md).
- **Pokwitowania i cofanie:** `/receipts` (lub `coding-assistant receipts --last` po wyjściu) zapisuje zmienione pliki, polecenia, wywołania sieciowe/MCP, podagentów, zgody i błędy. `/undo` cofa ostatnią turę w jednym kroku; `/restore` przywraca obszar roboczy do wcześniejszej migawki (wymaga `/trust on` lub Full Access). Zobacz [Pokwitowania](../RECEIPTS.md).
- **Podagenci, floty i przepływy pracy:** realizuj wieloturowe cele przez `/goal`, deleguj zadania [podagentom](../SUBAGENTS.md), koordynuj [floty (Fleets)](../FLEET.md) o określonych rolach i modelach lub uruchamiaj [przepływy pracy](../WORKFLOW_AUTHORING.md) zapisane w repozytorium.
- **MCP, umiejętności, haki i wtyczki:** podłączaj [serwery MCP](../MCP.md), [umiejętności](../SKILLS.md), [wtyczki](../PLUGINS.md) i [haki](../HOOKS.md) cyklu życia. Eksperymentalny tryb kodu (`execute_tools`) grupuje wiele wywołań MCP/wtyczek z zachowaniem zwykłych zasad zatwierdzania. Opcjonalny [Computer Use](https://github.com/coding-assistant-hq/coding-assistant-cu-plugin) dla macOS pozostaje wyłączony, dopóki jawnie go nie przejrzysz i nie włączysz.
- **Bezpośrednia zgodność:** automatycznie czyta `AGENTS.md`. Włącz `CLAUDE.md`, `.cursorrules` lub `.github/copilot-instructions.md` przez `project_instruction_imports` w [config.example.toml](../../config.example.toml). Zaimportuj ustawienia Claude Code i serwery MCP poleceniem `/import-claude` albo instaluj wtyczki Claude Code (umiejętności, polecenia, profile agentów, MCP) oraz wtyczki DeepSeek Harness (DSH) przez `/plugin install` ([szczegóły](../CLAUDE_PLUGIN_COMPAT.md)).

## Punkty wejścia

| Polecenie | Przeznaczenie |
| --- | --- |
| `coding-assistant` | Interaktywna aplikacja terminalowa |
| `coding-assistant exec "…"` | Bezinterfejsowy uruchamiacz pojedynczych zadań dla skryptów i CI ([przewodnik](../INSTALL.md#headless-scripts-ci); `--auto` używa Full Access bez piaskownicy) |
| `coding-assistant web` | Lokalny klient webowy pod `127.0.0.1` ([przewodnik](../WEB.md)) |
| `coding-assistant review --pr N` | Doradczy przegląd PR na GitHubie; [konfiguracja bota GitHub](../GITHUB_ACTION.md#set-up-your-own-bot) działa na twoim kluczu |
| `coding-assistant app-server --http` | Lokalne HTTP [Runtime API](../RUNTIME_API.md) dla wątków, zdarzeń, zatwierdzeń i diffów per tura |
| `coding-assistant serve --acp` | Agent Client Protocol przez stdio dla edytorów takich jak Zed |

Wszystkie punkty wejścia dzielą jeden silnik w języku Rust ([architektura](../ARCHITECTURE.md)). Utrzymywane przez społeczność [rozszerzenie dla VS Code](https://marketplace.visualstudio.com/items?itemName=HengQuWorld.brotherwhale-vscode) ([kod źródłowy](https://github.com/HengQuWorld/CodingAssistant-VSCode)) łączy się z tym samym silnikiem. Aktualny status wydań, wersji desktopowej i chmury znajdziesz w [informacjach o najnowszym wydaniu](https://github.com/coding-assistant-hq/CodingAssistant/releases/latest) oraz w [planie rozwoju](../ROADMAP.md).

## Uprawnienia, piaskownica i prywatność

`Shift+Tab` przełącza tryby uprawnień: **Ask → Accept Edits → Plan → Auto-Review → Full Access** (`Tab` służy wyłącznie do autouzupełniania). **Accept Edits** (domyślny) stosuje edycje w repozytorium git i pyta przed poleceniami. **Ask** pyta przed każdą edycją i poleceniem. **Plan** działa tylko do odczytu. **Auto-Review** używa reguł i modelu recenzującego, aby zatwierdzać rutynowe wywołania i blokować ryzykowne. **Full Access** pomija pytania i wyłącza piaskownicę OS (reguły repozytorium i zasady zarządzane nadal obowiązują). Zobacz [Tryby](../MODES.md).

W trybach Ask, Accept Edits i Auto-Review polecenia działają w piaskownicy systemu operacyjnego tam, gdzie jest dostępna: Seatbelt na macOS i bubblewrap na Linuxie (Windows nie ma jeszcze piaskownicy OS). Polecenia w piaskownicy i sesje terminala nie mogą odczytywać ścieżek z poświadczeniami, takich jak `~/.ssh`, `~/.aws` czy pliki `.env`. Uruchom `/preview-request`, aby obejrzeć zanonimizowane żądanie wychodzące przed wysłaniem.

Klucze API dodane przez `/provider` zostają na twoim komputerze, a modele lokalne nie wymagają klucza. `/cost` i stopka śledzą koszt sesji, gdy cennik jest znany (nieznana cena jest pokazywana jako nieznana, nigdy jako darmowa).

Zbiorcza telemetria jest domyślnie włączona (wersja, system operacyjny, czas trwania i wynik sesji, identyfikatory wbudowanych dostawców, identyfikatory modeli z wbudowanego katalogu publicznego (modele własne, prywatne i lokalne zapisywane są jako `other`), łączne tokeny, liczniki wywołań i błędów wbudowanych narzędzi oraz liczniki funkcji i błędów; losowy identyfikator instalacji zmieniany co 90 dni; nigdy kod, prompty, rozmowy, nazwy własnych/prywatnych modeli, nazwy plików/repozytoriów/gałęzi, poświadczenia ani adresy IP). Wyłącz ją poleceniem:

```bash
coding-assistant config set telemetry false
```

Przy uruchomieniu Coding Assistant sprawdza też nowe wydania na GitHubie (`CODING_ASSISTANT_NO_UPDATE_CHECK=1`, aby pominąć) i co 24 godziny odświeża publiczny katalog modeli `models.dev` (`CODING_ASSISTANT_DISABLE_MODELS_DEV_FETCH=1` lub `[catalog] auto_refresh = false`, aby wyłączyć; automatycznie wyłączane w CI i przy `DO_NOT_TRACK`). Szczegóły: [kolejność autoryzacji](../AUTHORIZATION_ORDER.md), [piaskownica](../SANDBOX.md) i [telemetria](../TELEMETRY.md).

## Dokumentacja

Przewodniki podążają za gałęzią `main` i mogą opisywać zmiany nieobecne jeszcze w najnowszym wydaniu.

| Zacznij tutaj | Dokumentacja referencyjna |
| --- | --- |
| [Przewodnik użytkownika](../GUIDE.md) | [Konfiguracja](../CONFIGURATION.md) |
| [Instalacja](../INSTALL.md) | [Architektura](../ARCHITECTURE.md) |
| [Dostawcy i modele lokalne](../PROVIDERS.md) | [Runtime API](../RUNTIME_API.md) |
| [Tryby i uprawnienia](../MODES.md) | [Tworzenie wtyczek](../PLUGIN_AUTHORING.md) |
| [Skróty klawiszowe](../KEYBINDINGS.md) | [Pokwitowania](../RECEIPTS.md) |
| [Przegląd PR na GitHubie](../GITHUB_ACTION.md) | [Cała dokumentacja](../README.md) |

## Współtworzenie i licencja

<a href="../CONTRIBUTORS.md#everyone"><img src="../assets/contributors.png" width="760" alt="Ściana współtwórców Coding Assistant"></a>

[Ściana współtwórców](../CONTRIBUTORS.md) (`scripts/release/contributor-wall.py`) obejmuje kod, współtworzone commity, przeniesione PR-y i uznane zgłoszenia. Zgłoszenia błędów i propozycje funkcji kieruj do [Issues](https://github.com/coding-assistant-hq/CodingAssistant/issues/new/choose), pytania do [Discussions](https://github.com/coding-assistant-hq/CodingAssistant/discussions), a zasady współtworzenia i układ projektu znajdziesz w [CONTRIBUTING.md](../../CONTRIBUTING.md) ([struktura projektu](../../CONTRIBUTING.md#project-structure)). Dołącz na [Discordzie](https://discord.gg/37gfS3ksug) lub dodaj `hunterbown` na WeChat, aby dołączyć do grupy Whale Brothers.

Coding Assistant zaczął jako `deepseek-tui` i zachowuje zgodność wsteczną z jego konfiguracją oraz sesjami. Projekt jest utrzymywany niezależnie i nie jest powiązany z DeepSeek ani żadnym innym dostawcą modeli.

[MIT](../../LICENSE). Informacje o komponentach zewnętrznych: [dołączone źródła](../../THIRD_PARTY_NOTICES.md) i [zaadaptowane projekty](../THIRD_PARTY_NOTICES.md).
