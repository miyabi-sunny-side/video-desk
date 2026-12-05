---
version: alpha
name: Sumi / video-desk
description: video-desk の画面の意匠。Sumi と Kinari を使う。
colors:
  primary: "#167966"
  accent: "#167966"
  accent-ink: "#167966"
  on-accent: "#ffffff"
  accent-subtle: "rgba(22, 121, 102, 0.10)"
  surface: "#f7f6f2"
  surface-raised: "#ffffff"
  input: "#f7f6f2"
  on-surface: "#262b2d"
  muted: "#5e676c"
  border: "#dcdad2"
  border-subtle: "#e7e5de"
  scrim: "rgba(38, 43, 45, 0.42)"
  link: "#145c50"
  danger: "#b83227"
  danger-subtle: "#faeaea"
  wash-base: "#efeee8"
  hover-1: "rgba(22, 121, 102, 0.08)"
  hover-2: "rgba(22, 121, 102, 0.14)"
typography:
  title:
    fontFamily: system-ui
    fontSize: 17px
    fontWeight: 600
    lineHeight: 1.3
  body:
    fontFamily: system-ui
    fontSize: 16px
    fontWeight: 400
    lineHeight: 1.6
  body-sm:
    fontFamily: system-ui
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: system-ui
    fontSize: 15px
    fontWeight: 500
    lineHeight: 1.2
  caption:
    fontFamily: system-ui
    fontSize: 12px
    fontWeight: 400
    lineHeight: 1.4
rounded:
  sm: 6px
  md: 8px
  lg: 12px
  full: 9999px
spacing:
  sp-1: 4px
  sp-2: 8px
  sp-3: 12px
  sp-4: 16px
  sp-5: 24px
components:
  nav-rail:
    backgroundColor: "{colors.wash-base}"
    textColor: "{colors.muted}"
    width: 68px
  app-header:
    backgroundColor: "{colors.wash-base}"
    textColor: "{colors.on-surface}"
    height: 44px
  sub-header:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.on-surface}"
    height: 44px
  hairline:
    backgroundColor: "{colors.border}"
    height: 1px
  hairline-subtle:
    backgroundColor: "{colors.border-subtle}"
    height: 1px
  card:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.lg}"
    padding: 12px
  button:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: 8px
  button-hover:
    backgroundColor: "{colors.hover-1}"
  button-pressed:
    backgroundColor: "{colors.hover-2}"
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-accent}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: 8px
  button-quiet:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.muted}"
    rounded: "{rounded.sm}"
  icon-button:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.sm}"
    size: 36px
  input:
    backgroundColor: "{colors.input}"
    textColor: "{colors.on-surface}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.sm}"
    padding: 8px
  modal:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.lg}"
    padding: 16px
  modal-scrim:
    backgroundColor: "{colors.scrim}"
  radio-selected:
    backgroundColor: "{colors.accent-subtle}"
    rounded: "{rounded.sm}"
  link:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.link}"
  error-banner:
    backgroundColor: "{colors.danger-subtle}"
    textColor: "{colors.danger}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.sm}"
    padding: 8px
  spinner:
    textColor: "{colors.accent}"
    size: 18px
  badge:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.muted}"
    typography: "{typography.caption}"
    rounded: "{rounded.full}"
    padding: 4px
  badge-accent:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.accent-ink}"
    typography: "{typography.caption}"
    rounded: "{rounded.full}"
    padding: 4px
---

# video-desk

## Overview

映像・静止画の制作と選別を行う PC 向け作業机の意匠規則。
主役は再生・確認する映像と静止画であり、周辺 UI は落ち着いた無彩色グラファイトと抑制した翡翠ティールのアクセントで脇役に徹する。
画面内の専門語彙は `docs/glossary.md` に集約する。

## Colors

暗色は Sumi（既定）、明色は Kinari とする。Sumi から設計し、両テーマで WCAG 2.2 AA（通常文字 4.5:1 以上、UI 部品・境界・フォーカス 3:1 以上）を保つ。
色は `client/src/global.sass` の CSS 変数で一元管理し、frontmatter は Kinari の値を持つ。

| 役割 | Kinari | Sumi |
|---|---|---|
| surface（キャンバス） | #f7f6f2 | #111416 |
| wash-base（レール・バー・フッター） | #efeee8 | #161a1e |
| surface-raised（カード・パネル） | #ffffff | #1d2227 |
| input（入力欄） | #f7f6f2 | #12161a |
| on-surface（本文） | #262b2d | #e8eef2 |
| muted（補助文） | #5e676c | #8d99a6 |
| border / border-subtle | #dcdad2 / #e7e5de | #2c333b / #22282f |
| accent / primary | #167966 | #2fb59b |
| accent-ink（アクセント文字） | #167966 | #67d9c2 |
| on-accent（Primary ボタン文字） | #ffffff | #091d19 |
| accent-subtle（選択面） | rgba(22, 121, 102, 0.10) | rgba(47, 181, 155, 0.14) |
| link | #145c50 | #67d9c2 |
| danger / danger-subtle | #b83227 / #faeaea | #f06a6a / #331b1d |
| scrim | rgba(38, 43, 45, 0.42) | rgba(6, 9, 11, 0.65) |
| hover-1 / hover-2 | rgba(22, 121, 102, 0.08) / rgba(22, 121, 102, 0.14) | #242a30 / #2c333b |

- `primary` は lint 用に `accent` と同値を持つ。
- 塗りつぶすアクセント面は画面・モーダルごとに唯一の主操作（Primary）と小バッジに絞る。
- 状態や分類を色だけで伝えず、短い状態名・アイコン・ARIA 属性を添える。
- テーマの保存キーは `video-desk:theme` とし、自動・ライト・ダークの 3 択を初回描画前に反映する。

## Typography

- 書体は `system-ui, sans-serif` とし、Web フォントを追加しない。
- 尺・fps・フレーム数・進捗・時刻・件数・テイク番号・seed などすべての数値は `font-variant-numeric: tabular-nums` で揃える。
- 見出し・本文・補助メタはサイズ・太さ・色・区切り線で明確に区別し、小見出しと補足文を同化させない。

## Layout & Spatial Budget

- **シェル構造**: 左端に 68px 固定常駐のアイコンレール（主要ビュー・ステージ・資産・環境設定を 1px 区切り線で分類）、上部に 44px 固定・1 行厳守のコンテキストバー（左端に棚開閉トグル、中央にプロジェクトタブ、右端に進行中状態と待機列切替）を置く。
- **左棚の開閉**: コンテキストバー左端トグルで左棚を開閉でき、状態は `localStorage` に保存する。左棚を閉じた時は右ステージが左レール以外の全幅へ広がり、詳細画面は左に大画面メディア・右に操作カード列の 2 ペイン構成となる。
- **空間予算**: 固定帯は 1 行（44px）に収め、二重・三重の固定ヘッダーを作らない。定常時の説明帯や空の通知領域を常設しない。
- **横スクロール禁止**: PC 標準幅（1440×900 / 1280×720）および狭幅（1024×768 / 800px）の両テーマでページ全体の横スクロールを発生させない。

## Elevation, Borders & Shapes

- 階層は背景と面の段差（`surface` → `surface-raised`）と 1px 境界（`border` / `border-subtle`）で示す。
- 中密度のまとまりは Surface 段差カード（角丸 12px）、項目内・項目間・セクション間の余白比率（4/8px < 12px < 16/24px）を守る。
- 影はメニューとモーダルの `0 8px 32px rgba(0, 0, 0, 0.25)` のみに限定する。
- 角丸は操作部品・入力欄 6px、行カード 8px、セクションカード・メニュー・モーダル 12px、状態チップ 9999px とする。
- フォーカスは共通の `:focus-visible`（2px `accent`・間隔 2px）で全操作部品に可視表示する。

## Action Hierarchy & Components

- **操作の 4 階層**:
  - **Primary**: 画面に 1 つだけの主操作（`accent` 塗り＋`on-accent` 文字）。
  - **Secondary**: 通常の副操作（`surface-raised`＋1px 境界）。
  - **Quiet**: 補助・低頻度操作（透明背景・枠なし、またはオーバーフローメニュー）。
  - **Destructive**: 取り消せない操作（`danger` 枠・文字、またはメニュー末尾の危険項目）。
- **排他操作の単一スロット化**: 待機列の停止⇄再開など排他な状態切替は 1 スロットで切り替える。既に確定した状態（採用済み等）は無効ボタンではなく静的な状態チップで示す。
- **アイコン**: `client/src/lib/Icon.svelte`（24×24、2px ストローク、Lucide 準拠）を単一の辞書とし、絵文字や記号で代用しない。ブランドマークと favicon は共通の SVG/PNG 資産を使う。
- **モーダル・メニュー**: ポップオーバー最前面レイヤーで表示し、Esc・外側クリック・閉じるボタンで閉じ、フォーカスをトリガーへ戻す。

## Anti-Patterns

- 固定ヘッダーを 2 段以上に膨らませ、映像・作業領域を圧迫すること。
- 主操作（Primary）を 0 個にして全員同格の枠ボタンで並べること、または 2 個以上並立させること。
- 同格の枠ボタンを 1 行に多数フラットに並べることや、意味を持たない無効ボタンを常設すること。
- 単一背景に境界も段差もなく複数グループをベタ積みすること。
- 色や不透明度だけで状態・無効を伝えること。
- `prefers-reduced-motion: reduce` を無視したアニメーションを残すこと。
