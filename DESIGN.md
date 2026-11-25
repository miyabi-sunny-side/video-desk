---
version: alpha
name: Sumi / video-desk
description: video-desk の画面の意匠。Sumi と Kinari を使う。
colors:
  primary: "#3f4bb0"
  accent: "#3f4bb0"
  accent-subtle: "rgba(63, 75, 176, 0.10)"
  surface: "#faf6ef"
  surface-raised: "#fffdf8"
  on-surface: "#3a2f28"
  muted: "#6f6257"
  border: "#e3d9c9"
  scrim: "rgba(58, 47, 40, 0.4)"
  link: "#14506e"
  danger: "#9c2b1d"
  danger-subtle: "#f9e9e4"
  wash-base: "#f6efe0"
  wash-raised: "#faf4ea"
  hover-1: "rgba(63, 75, 176, 0.10)"
  hover-2: "rgba(63, 75, 176, 0.16)"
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
  app-header:
    backgroundColor: "{colors.wash-base}"
    textColor: "{colors.on-surface}"
    height: 48px
  sub-header:
    backgroundColor: "{colors.wash-raised}"
    textColor: "{colors.on-surface}"
    height: 40px
  hairline:
    backgroundColor: "{colors.border}"
    height: 1px
  card:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.md}"
    padding: 10px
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
    textColor: "{colors.surface-raised}"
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
    backgroundColor: "{colors.surface}"
    textColor: "{colors.on-surface}"
    typography: "{typography.body}"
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
---

# video-desk

## Overview

言葉と絵から動画を頼み、出来た動画をその場で見る、1 画面の道具。主役は「頼む欄」と「出来た動画」で、
広い窓では 2 カラムにして左に動画の並び、右に頼む欄を置く（user、2026-11-25）。
動画はつなぐ順に上から並べ、左端をつかんで順番を入れ替える（user、2026-11-25）。つないだ動画は動画の終わりで 1 秒ほど止まる（user、2026-11-25）。どこで止まるかは並びの中の印で示す。
書き出す前に、つないだ動画をページの上で続けて再生して確かめられる（user、2026-11-25）。使い方の説明文は常設せず、絵の役割は枠の名前で伝える。
書かせた prompt は、頼む欄の中の別の欄で直してから作れる。その流れと、言葉だけで作る流れは、言葉の欄のすぐ側のスイッチで切り替える。prompt の欄の側には、選んだ所を訳し直す窓を開く操作を置く（user、2026-11-25）。
動画はラベルで分け、ラベルは題の行のタブで切り替える（user、2026-11-25）。R18 のラベルの動画は、そのタブを開いた時にだけ出す。
Sumi family の共通デザイン原本（rust-svelte-template、2026-11-24 参照）から、使う規則だけを取り込んだ。

## Colors

暗色は Sumi、明色は Kinari。Sumi から設計し、両方で確かめる。色は `client/src/global.sass` の CSS 変数を使う。
frontmatter は Kinari の値を持つ。

| 役割 | Kinari | Sumi |
|---|---|---|
| surface | #faf6ef | #191919 |
| surface-raised | #fffdf8 | #232323 |
| on-surface | #3a2f28 | #e6e6e6 |
| muted | #6f6257 | #9a9a9a |
| border | #e3d9c9 | #333333 |
| accent / primary | #3f4bb0 | #9aa5ff |
| accent-subtle | rgba(63,75,176,.10) | rgba(154,165,255,.15) |
| link | #14506e | #7fdbff |
| danger | #9c2b1d | #ff6b6b |
| danger-subtle | #f9e9e4 | #3a1a1a |
| scrim | rgba(58,47,40,.4) | rgba(0,0,0,.6) |
| wash-base | #f6efe0 | #232323 |
| wash-raised | #faf4ea | #191919 |
| hover-1 | rgba(63,75,176,.10) | #333333 |
| hover-2 | rgba(63,75,176,.16) | #3d3d3d |

`primary` は lint 用に `accent` と同値を持つ。
アクセントの面は、画面に 1 つの主ボタン（頼む操作）だけに使う。ほかは、選ばれている選択肢の縁と accent-subtle の地、
開いているタブの下線、フォーカス、処理中のスピナー、つかんでいる仕事の縁と地、落とす位置の線、通し再生で映っている仕事の縁と印、入っているスイッチの縁・地・つまみに限る。
danger は「失敗した理由」「受け付けなかった理由」「消す操作」に使い、色だけに頼らず短い状態名とアイコンを添える。
絵と動画の上に重ねる札と操作は scrim の地に白い字で描き、絵の色に左右されないようにする。
通常文字は両テーマで WCAG AA の 4.5:1 以上を保つ。

### テーマの状態

`:root` を Sumi の値と `color-scheme: dark` にする。`data-theme="light"` で Kinari、`data-theme="dark"` で Sumi を明示する。
自動では属性と保存キー（`video-desk:theme`）を消し、OS の `prefers-color-scheme` に従う。
設定は localStorage に保存し、初回描画の前に適用する。

## Typography

書体は system-ui で、Web フォントを足さない。サイズ・太さ・行高は frontmatter の 5 役割を使う。
頼む欄の文は 16px、仕事の文は 15px、補足と時刻は 12px の muted、時間と数値は等幅の数字（tabular-nums）にする。
書き直された prompt は等幅にせず、本文と同じ書体の 12px で、改行を保って折り返す。

## Layout

- app header は全幅・高さ 48px・sticky で、wash-base と 1px の下境界を使う。左からアプリ名、ラベルのタブ、タブのすぐ後ろにラベルを足す 36px のアイコンボタンを並べ、右端に 36px のメニューボタンを置く。
  幅 480px 未満ではアプリ名を出さず、行をタブに譲る。
- タブが入りきらない時は、タブの列だけを横に流す。スクロールバーは出さず、続きがある側の端をぼかして示す。開いているタブは見える所へ寄せる。
- 幅 960px 以上は 2 カラム。左に動画の側（残りの幅）、右に頼む欄（420px）、間は 24px、全体は中央で最大 1240px。
  頼む欄は header の下 24px に貼り付き、動画を流している間も見える。窓より高い時だけ、頼む欄の中を縦に流す。
- 幅 960px 未満は 1 カラムで最大 720px。頼む欄を上、動画の側を下に置く。
- 通し再生の間は、頼む欄の場所に再生の面を置き、頼む欄は出さない。幅 960px 以上では再生の面を広い側（残りの幅）、動画の側を 420px の列にして、
  再生の面を header の下 24px に貼り付ける。960px 未満では再生の面を上、動画の側を下に置き、窓の高さが 640px 以上なら再生の面を header のすぐ下に貼り付けて、仕事の並びをその下で流す。
  並びの中で見える所へ運ぶ仕事は、貼り付いた再生の面の下へ運ぶ。
- 左右の余白 12px、上下は狭幅 16px・広幅 24px（境は 768px）。
- 頼む欄は上から、言葉の欄、流れを選ぶスイッチ、入の時だけ prompt の欄、絵の枠の並び、選択肢（長さ・向き・モデル）と主ボタン、閉じた詳しい設定、受け付けなかった理由。
  動画の側は上から、ラベルの書き出しの状態、仕事の並び。
- 仕事はつなぐ順に上から並べる。どれが先かは、つかむ所の番号で示す。
- 絵の枠は同じ大きさで横に並べ、入りきらなければ折り返す。枠の種類ごとに形を変えない。
- 仕事の並びはページの通常スクロールで流す。幅 320px 以上でページを横にはみ出させない。長い文は欄と仕事の中で折り返す。
- 余白は 4/8/12/16/24px。通常ボタンの横 14px、主ボタンの上下 10px・左右 24px は部品固有の値とする。
- 通常時に、空の通知の場所や、仕事が無い時の説明を置かない。

## Elevation & Depth

階層は面の濃淡と 1px の境界で示す。影はメニューとモーダルの `0 8px 32px rgba(0,0,0,.25)` だけに使う。
フォーカスは共通の `:focus-visible` に 2px の accent の輪郭と 2px の間隔を付ける。

## Shapes

角丸は小部品 6px、欄・絵の枠・仕事 8px、モーダルとメニュー 12px。9999px は選択肢の粒・スイッチ・スピナーだけに使う。

## Components

### 絵の枠

- 空の枠は 1px の破線、足す印のアイコンと枠の名前。絵が入ると実線になり、絵を枠いっぱいに切らずに見せ、左下に名前の札、右上に外す操作を重ねる。
- 枠を選ぶと絵を選ぶ窓が開く。file を枠へ落とす・貼る操作も同じ結果にする。落とせる間は accent の縁と accent-subtle の地で示す。
- 枠の役割の説明は常設しない。hover の説明（title）に留める。

### 選択肢

長さや向きのように数個から 1 つを選ぶ物は、粒の並び（中身はラジオ）にする。選ばれた粒は accent の縁と accent-subtle の地。
組の名前は左に muted の 14px で 1 度だけ書く。

動画のモデルは、頼む欄のセレクトボックスで選ぶ（user、2026-11-25）。数と名前が設定で決まり、名前が長くなり得るので、粒にしない。
セレクトボックスは入力欄と同じ面（surface-raised、1px の枠、6px の角丸）と 14px の字にし、名前を左に muted の 14px で書く。欄より長い名前は省略記号で切り、ページをはみ出させない。
主ボタンのすぐ左に置き、行に入りきらない時は主ボタンと一緒に次の行の右へ送る。選ぶ物が 1 つの時は出さない。

### スイッチ

入か切かの 2 つから選ぶ物は、スイッチ（中身はチェックボックス）にする。幅 36px・高さ 20px・9999px の角丸の溝に、12px のつまみを置く。
切は border の縁と muted のつまみ、入は accent の縁・accent-subtle の地・accent のつまみで、つまみを右へ寄せる。色だけに頼らず、つまみの位置で示す。
名前は右に 14px で書き、名前を押しても切り替わる。フォーカスは溝に輪郭を付ける。

### prompt の欄

- スイッチが入の時だけ、スイッチのすぐ下に出す。入力欄と同じ面で、字は 14px。prompt は等幅にしない。
- 欄のすぐ上の 1 行に、左へ書かせる操作、右へ欄の一部に行う操作（訳し直す）を置く。どちらも短い動詞の通常ボタンにする。キーボードの順では、右の操作は欄の後に来る。
- 欄の一部に行う操作は、欄の中にカーソルか選択が在り、対象になる文が在る間だけ押せる。押した時に、欄のフォーカスと選択を失わせない。
- 書かせている間は、書かせる操作をやめる操作に替え、その右にスピナーと短い文を出す。同じ 1 つのボタンのままにして、フォーカスを失わせない。欄は書き換えられない状態にし、主ボタンは押せない状態にする。
- 書き上がった時に欄へフォーカスを移すのは、フォーカスが書かせた操作の上に在るか、どこにも無い時だけにする。利用者がほかの欄で書いている時は奪わない。
- 書けなかった理由は、欄のすぐ上に error-banner で出す。詳しい理由は既定で閉じた開閉に入れる。
- 欄の下の補足は 12px。頼んだ内容が書かせた後に変わった事は muted、prompt に入らなかった部分は danger で出す。手順の言い直しは 14px で、既定で閉じた開閉に入れる。伝える事がある時だけ出し、場所を予約しない。
- 利用者が書いた prompt を別の文に置き換える操作（書かせ直す、仕事を頼む欄へ戻す）は、モーダルで確かめる。最初のフォーカスは置き換える側に置かない。ページが入れたままの文（書かせた文、仕事から戻した文、頼んだ直後の文）は確かめずに置き換える。

### 訳し直す窓

- モーダルの中に、上から、今の英文、日本語の欄、新しい英文、操作（右寄せ）を置く。説明の文と欄の見出しは置かない。
- 英文は欄にせず、左に 2px の border の線を引いた 14px の文にする。今の英文は muted、新しい英文は on-surface にして、置き換わる側を目立たせる。
- 訳している間はスピナーと短い文、訳せなかった時と、訳に残らなかった部分が在る時は、danger の文とアイコンで伝える。やり直す操作は 36px のアイコンボタンにする。
- 開いた時のフォーカスは日本語の欄、英文が出たら置き換える操作へ移す。閉じたら prompt の欄へ戻し、対象の文を選んだ状態にする。
  押した操作が押せなくなる間（訳している間）は、フォーカスを日本語の欄へ移して、窓の外へ出さない。

### 仕事

- 1 つの仕事は surface-raised、1px の枠、8px の角丸の面。左端に帯を置き、その右に、動画があれば上端いっぱいに置いて、下に状態・頼んだ文・時刻と使った絵・操作を並べる。
- 左端の帯は幅 36px、仕事の高さいっぱいで、右に 1px の境界を引く。上から、つかむ所と、つなぎ目の印を置く。帯を上から下へ読むと、つなぐ順とつなぎ目が並ぶ。
  通し再生の間だけ、帯の上端に、その動画から再生を始める印を足す。
- つかむ所は帯の残りの高さいっぱいの枠の無いボタン。上に番号（12px、tabular の数字）、その下に grip のアイコン（muted）。ホバーは hover-1、カーソルは grab。
  番号は、書き出しでつなぐ動画にだけ、つなぐ順に付ける。動画の無い仕事には付けない。入れ替える相手が無い時は押せない。
- つなぎ目の印は帯の下端、動画の終わりに置く 36px の枠の無いアイコンボタンで、つないだ動画がその動画の後で止まるかを示し、押すと切り替わる。番号の付く動画にだけ出す。
  止まる所は pause のアイコン（on-surface）、止まらずに次へ続く所は下向きの二重の山形（muted）。形で区別し、色だけに頼らない。どの動画にも出るので、アクセントは使わない。説明は hover（title）に留める。
- 順番は、つかむ所をつかんで落とすか、つかむ所にフォーカスして上下の矢印キーで入れ替える。指でもつかめるように、つかむ所ではページを流さない。
- つかんでいる間は、どの仕事も高さ 64px の 1 行（つかむ所、小さい動画、文の 1 行）に畳み、行をポインタの在る所に置く。つなぎ目の印は出さない。落とす先が近くに並ぶようにするためで、ページの高さは変えない。
  つかんでいる行は accent の縁と accent-subtle の地、落とす位置は行の間の 2px の accent の線で示す。動かない位置では線を出さない。Esc でやめる。
- 進行中の状態はスピナーと短い文、失敗は danger の文とアイコン。出来た仕事には状態の文を出さない（動画が状態を示す）。
- 定型の操作（ラベルを移す・もう一度・直す・消す）は 36px のアイコンボタンで右に寄せる。進行中の仕事を止める操作だけは短い動詞のボタンにする。
- ラベルを移す操作は、どの仕事にも出す（user、2026-11-25）。移す先はモーダルの中の選択肢の並びから選ぶ。移す先がまだ無い時は、モーダルの中でそう伝え、足し方を 1 行で添える。
- 書き直された prompt・失敗の詳しい理由・seed・使ったモデルは、既定で閉じた開閉に入れる。
- 動画から 1 コマを取り出す操作は既定で閉じ、アイコンボタンで開く。開くと動画のすぐ下の 1 行に、コマ送りのアイコンボタン・今のコマの位置（tabular の数字）・取り出し先を選ぶ短い動詞のボタンを並べる。狭い幅では折り返す。
- 消す操作はモーダルで確かめる。最初のフォーカスは消す側に置かず、取り消しは Esc と外側でもできる。

### ラベルのタブ

- タブは header の高さいっぱいの、枠の無いボタン。閉じているタブは muted の字、開いているタブは on-surface の字と下端 2px の accent の線で示す。面は塗らない。
- 名前は 1 行で、長い名前は省略記号で切る。件数は添えない。
- R18 のラベルは、名前の後ろに「R18」の札（12px、1px の枠、9999px の角丸、muted）を添える。色では区別しない。ラベルを選ぶほかの場所でも同じ札を使う。
- タブへの操作（ラベルの動画をつないで再生する・つないで depot へ書き出す（user、2026-11-25）・名前と種類の変更・削除）は常設せず、タブのメニューに入れる。右クリック・長押し・キーボードのどれでも開き、タブの下端に接して、窓の内側に収める。見た目はメニューのドロップダウンと同じ。
- メニューは最も長い項目の幅を取り、項目を折り返す前に窓の内側へ寄せる。
- 今はできない操作はメニューから消さず、押せない項目にして、理由を 12px で添える。
- 矢印キーはフォーカスだけを動かし、タブは Enter か Space で開く。通りすがりに別のラベルの中身を出さない。
- タブを切り替えたら、前のタブの動画はすぐに消し、読み終えるまで別のラベルの動画を出さない。
- 頼む欄の中身は、R18 のタブとそれ以外のタブで別々に持つ。R18 のタブで書いた文と絵を、ほかのタブに出さない。同じ側のタブの間では、欄の中身はそのまま付いて行く。
- R18 を外す操作は、動画が広く出るようになるのでモーダルで確かめる。R18 にする操作は確かめない。

### ラベルの書き出しの状態

- ラベルの動画をつないで depot へ書き出す操作は、そのラベルのタブを開き、進み具合と結果を仕事の並びのすぐ上の 1 行で示す。伝える事がある間だけ出し、場所を予約しない。
- 行は仕事と同じ面（surface-raised、1px の枠、8px の角丸）で、14px の字。進行中はスピナーと短い文、失敗は danger の文とアイコン。出来た時は短い文と、depot の物へ行く link。
- 失敗の詳しい理由は既定で閉じた開閉に入れる。やり直す・片付ける操作は 36px のアイコンボタンで右に寄せ、進行中は出さない。
- R18 のラベルの書き出しの状態は、そのタブを開いた時にだけ出す。

### 通し再生

- 再生の面は仕事と同じ面（surface-raised、1px の枠、8px の角丸）。上端に絵を置き、その下に 2 行: 再生と位置の行、先へ進む操作と閉じる操作の行（右寄せ）。説明の文は置かない。
- 絵の枠は 1 本目の動画の形にする。形の違う動画は中央に収め、余白を黒にする。書き出す動画と同じ見え方にするためである。
  絵の高さは、窓の高さから header と操作の行を引いた分（1 カラムでは窓の半分）までにし、越える時は枠の幅を狭めて面の中央に置く。
- 位置の線は、つないだ動画の全体を表す。動画ごとの塊（高さ 6px、2px の角丸）と、止まる所の細い線（高さ 2px）を、長さに比例して 1 列に並べる。色は muted。
  塊の終わりには 1px の切れ目を入れ、止まらずに続く所でも動画の境が分かるようにする。今の位置は幅 4px・高さ 20px の on-surface のつまみで示す。アクセントは使わない。
- 時刻と全体の長さは 12px の muted、tabular の数字。今どの動画かは文字で繰り返さず、位置の線と並びの印で示す。
- 並びの中で、映っている動画の仕事は縁を accent にし、帯の上端の印を塗りつぶした形と accent の色にする。ほかの仕事の印は線だけの形で muted。色だけに頼らず、形でも区別する。
  印は 36px の枠の無いアイコンボタンで、番号の付く動画にだけ出す。つかんでいる間の畳んだ行には出さない。
- 再生の操作は 36px のアイコンボタン。先へ進む操作（書き出し）は短い動詞の通常ボタンにし、主ボタンにはしない。今はできない時は押せない状態にして、理由を 12px の muted で添える。
- 絵の上の scrim とスピナーは、待ちが続く時にだけ出す。すぐに出る絵を覆わない。動画から動画へ移る時に、絵を消したり黒を挟んだりしない。
- 読めなかった時は、絵の下端に scrim の地・白い字で短い文とアイコンを重ね、読み直す 36px のアイコンボタンを添える。再生の面の高さは変えない。
- 再生の面のキーは、フォーカスが面の中に在る時にだけ効かせる。開いた時のフォーカスは再生の操作に置き、閉じたら開いたタブへ戻す。

### 絵を選ぶ窓

モーダルの中に、file を選ぶ操作と絞り込みの欄を 1 行に置き、その下に絵を同じ大きさの格子で並べる。
格子だけはモーダルの中で縦にスクロールしてよい。絵には名前を重ねず、hover の説明と accessible name に持たせる。
複数を選べる時は、選んだ絵を accent の縁と、選んだ順の番号の札（左上、accent の地）で示す。まとめて入れる操作は絞り込みと同じ行の右に置き、1 枚も選んでいない間は押せない。もう入らない時は、残りの絵を薄くして選べなくする。

### アイコン

`client/src/lib/Icon.svelte` を辞書の正とする。絵文字や文字記号をアイコンの代わりに使わない。
SVG は 24×24、currentColor の 2px 線、丸い端と角、サイズは 1.2em。

### メニューとテーマ設定

メニューは右上のボタンに接するドロップダウン。上端を header の下端、右端をボタンの右端にそろえる。
最小幅 180px、1px の枠と 12px の角丸、背景は surface-raised。Esc と外側のクリックで閉じ、フォーカスをメニューボタンへ戻す。
テーマ設定は中央のモーダルで、自動・ライト・ダークのラジオを選ぶと即時に反映する。

### 入力と操作部品

- 通常ボタンは surface-raised、1px 枠、6px 角丸、上下 8px・左右 14px。ホバーは hover-1、無効は不透明度 50%。
- 主ボタンは accent の面に surface の字。画面に 1 つだけ置く。
- 入力欄は surface-raised、1px 枠、8px 角丸。placeholder は muted。
- モーダルの中の Tab は、押せる物だけを巡る。フォーカスを持っていた物が消えた・押せなくなった時は、次の Tab で窓の中へ戻す。日本語の変換中のキー（Esc など）では閉じない。
- モーダルは中央、12px 角丸、16px 余白と scrim。幅は 360px まで、絵の格子を持つ物と、文を読み比べる物だけ 720px まで。閉じるボタン・Esc・scrim で閉じる。
- 動きは 150ms 以下の変化とスピナーに限る。`prefers-reduced-motion: reduce` では止める。

## Verification

`designmd lint` は形式を検査する。画面への適用は Chromium で確かめる（`npm --prefix client run test:e2e`）:
明暗、幅 1280・400・320px で、長い文・絵・出来た仕事・失敗した仕事・入りきらない数のタブ・書き出しの失敗と結果を並べ、タブのメニューとモーダルを開き、仕事をつかみ、通し再生を開き、
スイッチを入れて長い prompt を書かせ、訳し直す窓を開いて、
ページの横のはみ出しが 0px であること、スイッチを入れてもモデルの欄と主ボタンが同じ行の同じ位置に在ること、prompt を書かせて訳し直して頼むまでをキーボードだけで行えること、1280px では 2 カラム・400px と 320px では 1 カラムであること、キーボードだけで頼めること、タブとそのメニューをキーボードで使えること、
仕事の順番をマウス・キーボード・指で入れ替えられること、つなぎ目の印をマウスとキーボードで切り替えられること、
通し再生をマウスとキーボードで止め・動かせること、動画から動画へ移る時に黒い絵が挟まらないこと、1280px では再生の面が並びの右・400px と 320px では並びの上に在ること。
