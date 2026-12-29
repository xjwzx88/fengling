<p align="center"><a href="../../README.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.en.md">English</a> | <a href="README.ja.md">日本語</a> | <a href="README.es.md">Español</a> | <a href="README.vi.md">Tiếng Việt</a> | <b>Deutsch</b></p>

<p align="center">
  <img src="../../assets/icon/fengling-mark.svg" alt="Fengling-Symbol" height="108">
</p>

<h1 align="center">风铃 Fengling</h1>

<p align="center"><strong>Lokale Intelligenz. Präzise Sätze.</strong></p>

<p align="center">
  <a href="https://qingjian.app/download"><img src="https://img.shields.io/github/v/release/fengling-team/fengling?label=stable" alt="stable release"></a>
  <a href="https://github.com/qingjian-team/qingjian/releases"><img src="https://img.shields.io/github/downloads/fengling-team/fengling/total?label=downloads" alt="GitHub downloads"></a>
  <a href="https://github.com/qingjian-team/qingjian/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/fengling-team/fengling/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="https://github.com/qingjian-team/qingjian/stargazers"><img src="https://img.shields.io/github/stars/fengling-team/fengling?style=flat&amp;label=Stars" alt="GitHub Stars"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/macOS-13%2B-blue?logo=apple&amp;logoColor=white" alt="macOS 13+"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/Windows-10%2F11-blue?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0wIDBoMTEuNHYxMS40SDB6TTEyLjYgMEgyNHYxMS40SDEyLjZ6TTAgMTIuNmgxMS40VjI0SDB6TTEyLjYgMTIuNkgyNFYyNEgxMi42eiIvPjwvc3ZnPg==" alt="Windows 10/11"></a>
  <a href="https://qingjian.app/docs/platforms/linux"><img src="https://img.shields.io/badge/Linux-Fcitx5%20%7C%20IBus%20%7C%20Fcitx4-blue?logo=linux&amp;logoColor=white" alt="Linux: Fcitx5, IBus, Fcitx4"></a>
  <a href="https://qingjian.app/docs/platforms/android"><img src="https://img.shields.io/badge/Android-8.0%2B%20preview-lightgrey?logo=android&amp;logoColor=white" alt="Android 8.0+: Vorschau"></a>
</p>

<p align="center">
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily?language=Rust" alt="fengling-team/fengling | Trendshift" width="250" height="55"></a>
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily" alt="fengling-team/fengling | Trendshift" width="250" height="55"></a>
</p>

Fengling ist eine quelloffene, plattformübergreifende intelligente Pinyin-Eingabemethode. Sätze, Korrekturen und Lernen laufen auf Ihrem Gerät: kein Konto, und Ihre Eingaben werden nie hochgeladen.

https://github.com/user-attachments/assets/d145fde9-a641-4543-8b15-dd7a2685de3d

Das Video zeigt, wie Fengling unter macOS lange Sätze mit einem lokalen Satzmodell eingibt.

## Funktionen

- **Satzmodelle auf dem Gerät**: zwei Modelle, die vollständig offline laufen und sich in den Einstellungen unter „Experimentell“ herunterladen lassen. Zhiyi, trainiert und lizenziert vom Autor von [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime), liest den Text vor dem Cursor und wählt danach den ersten Kandidaten; Hanzhang Tongbian, von Fengling selbst trainiert, erzeugt ganze Sätze direkt aus dem Pinyin. Siehe [Sätze, Abkürzungen und Korrektur](https://qingjian.app/docs/input/sentence).
- **Sätze und Korrektur**: Satzeingabe, abgekürztes Pinyin, Rechtschreibkorrektur und unscharfes Pinyin.
- **Viele Eingabearten**: volles Pinyin, neun Shuangpin-Schemata, Dachen-Zhuyin, Wubi und Hilfscodes. Siehe [Pinyin-Schemata und unscharfes Pinyin](https://qingjian.app/docs/input/fuzzy-and-shuangpin) und [Wubi und gemischte Eingabe](https://qingjian.app/docs/input/wubi).
- **Lernt Ihre Gewohnheiten**: gewählte Wörter, selbst angelegte Wörter und häufige Wortverbindungen rücken nach vorn. Siehe [Tippgewohnheiten](https://qingjian.app/docs/personalize/habits).
- **Vom Computer aufs Handy**: kopierter Text und Bilder werden zwischen Geräten im selben Netzwerk synchronisiert, ohne Umweg über einen Server. Siehe [Zwischenablage im lokalen Netzwerk synchronisieren](https://qingjian.app/docs/personalize/clipboard-sync).
- **Übersetzungen neben den Kandidaten**: rechts neben jedem Kandidaten kann eine Übersetzung auf Englisch, Japanisch, Spanisch, Vietnamesisch oder Deutsch stehen – oder keine. Siehe [Übersetzungen neben den Kandidaten](https://qingjian.app/docs/learning/translation).

## Herunterladen und loslegen

| Plattform | Installation |
|---|---|
| macOS 13+, Windows 10 / 11 | [Installationsprogramm herunterladen](https://qingjian.app/download); die Schritte stehen unter [Installation](https://qingjian.app/docs/getting-started/install) |
| Linux | deb- / rpm-Pakete, AppImage oder Installation aus dem Quellcode; die Kandidaten nutzen das Kandidatenfenster von Fcitx5, IBus oder Fcitx4. Siehe [Linux](https://qingjian.app/docs/platforms/linux) |
| Android 8.0+ | Vorschau. Die arm64-APK gibt es unter [GitHub Releases](https://github.com/qingjian-team/qingjian/releases/latest); zum Aktivieren siehe [Android](https://qingjian.app/docs/platforms/android), zum Bauen aus dem Quellcode [apps/android](../../apps/android/README.md) |

Was jede Plattform unterstützt, steht unter [Unterschiede zwischen den Plattformen](https://qingjian.app/docs/platforms/differences). Wählen Sie nach der Installation Fengling in den Eingabequellen des Systems aus und tippen Sie los; für den Einstieg lesen Sie [Die erste Eingabe](https://qingjian.app/docs/getting-started/first-input).

**Offizielle Veröffentlichungskanäle**: Derzeit gibt es nur diese; ein „Fengling“ von anderswo ist keine offizielle Veröffentlichung.

- [Die Download-Seite der Website](https://qingjian.app/download)
- [GitHub Releases](https://github.com/qingjian-team/qingjian/releases)
- Der Quark-Drive-Link im Änderungsprotokoll jeder Version

Fengling ist bisher in keinem Paketmanager veröffentlicht.

## Daten und Datenschutz

- **Kein Konto, keine Telemetrie, keine eigenen Server.**
- Pinyin-Umwandlung, Wörterbuch, lokale Modelle und das Lernen Ihrer Gewohnheiten laufen auf Ihrem Gerät; Eingabemenge und Vokabelaufzeichnungen bleiben ebenfalls auf diesem Rechner. Das Eingabeprotokoll lässt sich in den Einstellungen ausschalten oder leeren.
- Die Update-Prüfung fragt die Versionsliste bei der Website ab und lässt sich in den Einstellungen ausschalten.
- **KI-Dienste sind standardmäßig aus.** Wenn Sie sie einschalten, sendet Fengling Ihre aktuelle Eingabe und den umgebenden Text direkt an den Anbieter, den Sie selbst eingerichtet haben – nie über Fengling; aus Passwortfeldern wird nie etwas gesendet.

Was über das Netzwerk geht und was auf diesem Rechner gespeichert wird, steht unter [Datenschutz](https://qingjian.app/docs/help/privacy).

## Dokumentation, Feedback und Mitwirken

- [Benutzerdokumentation](https://qingjian.app/docs): Installation, Einstellungen, Eingabe, Deinstallation und häufige Fragen.
- [Ein Problem melden oder einen Vorschlag machen](https://github.com/qingjian-team/qingjian/issues/new/choose); Sie können auch der [QQ-Testgruppe](https://qm.qq.com/q/jBvn2gGTxm) beitreten.
- Sie möchten mitwirken? Beginnen Sie mit der [Entwicklerdokumentation](../) und den [Beitragsregeln](../contributing.md).

Fengling ist über den [offiziellen Kanal](https://qingjian.app/download) kostenlos erhältlich. Der Code steht unter der Lizenz [GPL-3.0-or-later](../../LICENSE); Projektname und Logo sind nicht von der Code-Lizenz umfasst. Mitgelieferte Daten haben eigene Quellen und Lizenzen – siehe die [Liste der Datenquellen](../design/landscape.md).

## Community-Projekte

Werkzeuge und Ressourcen, die Entwickler aus der Community für Fengling gebaut haben. Sie werden von ihren Autoren unabhängig gepflegt; das Fengling-Team prüft ihre Inhalte nicht.

| Projekt | Beschreibung |
| --- | --- |
| [Fengling-Wörterbuch-Skill](https://skillhub.cn/skills/user_7ce48f6f/fengling-dict-skillhub) (SkillHub) | Lässt einen KI-Agenten Pinyin- und Wubi-Wörterbücher für Fengling erstellen, erweitern und prüfen. |
| [Fengling-Wörterbuchsammlung](https://gitee.com/seaworld/fengling-vocabulary-bank) | Fachwörterbücher, die mit dem Skill oben erzeugt wurden (Mathematik, Physik, Maschinenbau, Werkstoffe, Internetslang und mehr); direkt über „Wörterbücher → Wörterbuch importieren“ in den Einstellungen importierbar. |

Du hast etwas auf Basis von Fengling gebaut? [Eröffne ein Issue](https://github.com/qingjian-team/qingjian/issues/new/choose) und erzähl uns davon.

## Star History

<p align="center">
  <a href="https://www.star-history.com/#fengling-team/fengling&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=fengling-team/fengling&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=fengling-team/fengling&type=Date" alt="GitHub-Stern-Verlauf von Fengling" width="600">
    </picture>
  </a>
</p>
