<script lang="ts">
  import {
    Refused,
    addLabel,
    changeLabel,
    removeLabel,
    type Label,
  } from "./api";
  import Icon from "./Icon.svelte";
  import {
    DEFAULT_LABEL,
    hiddenTabs,
    labelProblem,
    stepTab,
    zoneWarning,
  } from "./labels";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import Modal from "./Modal.svelte";
  import { previewBlock } from "./preview";
  import { askPreview, refreshLabels, select, shelf } from "./shelf.svelte";

  /** How long a finger rests on a tab before its menu opens. */
  const LONG_PRESS_MS = 500;
  /** How far a resting finger may stray. */
  const LONG_PRESS_SLOP = 10;

  type Dialog =
    | { kind: "add" }
    | { kind: "rename"; label: Label }
    /** Making an R18 label an ordinary one puts its jobs back into every list: asked first. */
    | { kind: "open"; label: Label }
    | { kind: "failed" };

  let strip = $state<HTMLElement | undefined>();
  /** On which sides tabs are out of sight: the row fades out there. */
  let hidden = $state({ before: false, after: false });
  let menu = $state<{ id: string; x: number; y: number } | null>(null);
  /** The label the menu is about, as it is now: what can be done with it follows the labels as they are read. */
  const menuLabel = $derived(
    shelf.labels?.find((label) => label.id === menu?.id) ?? null,
  );
  let dialog = $state<Dialog | null>(null);
  let name = $state("");
  let r18 = $state(false);
  let problem = $state<string | null>(null);
  let busy = $state(false);
  /** Where the focus goes back to when the menu closes: the tab it was opened from. A dialog opened from the menu gives the focus back to the same tab. */
  let back: HTMLElement | null = null;
  let press: { timer: number; x: number; y: number } | null = null;
  /** A long press opened the menu: the click that ends the press does not open the tab. */
  let pressed = false;

  function tab(id: string): HTMLElement | null {
    return document.getElementById(`tab-${id}`);
  }

  function look() {
    if (strip) {
      hidden = hiddenTabs(
        strip.scrollLeft,
        strip.clientWidth,
        strip.scrollWidth,
      );
    }
  }

  /** The tab that was brought into sight last. */
  let shown: string | null = null;

  // A tab is brought into sight when it is opened: once, so that tabs the user moved by
  // hand stay where they were put while the labels are read again and again.
  $effect(() => {
    if (shelf.labels && shown !== shelf.current) {
      shown = shelf.current;
      tab(shelf.current)?.scrollIntoView({
        inline: "nearest",
        block: "nearest",
      });
    }
    look();
  });

  /** A wheel that turns up and down moves the tabs sideways, when there are more than fit. */
  function sideways(row: HTMLElement) {
    const onwheel = (event: WheelEvent) => {
      const room = row.scrollWidth > row.clientWidth;
      if (room && Math.abs(event.deltaY) > Math.abs(event.deltaX)) {
        event.preventDefault();
        row.scrollLeft += event.deltaY;
      }
    };
    row.addEventListener("wheel", onwheel, { passive: false });
    return { destroy: () => row.removeEventListener("wheel", onwheel) };
  }

  function open(label: Label) {
    if (pressed) {
      pressed = false;
      return;
    }
    select(label.id);
  }

  function openMenu(label: Label) {
    const at = tab(label.id);
    if (at) {
      const rect = at.getBoundingClientRect();
      back = at;
      menu = { id: label.id, x: rect.left, y: rect.bottom };
      // the labels of the tabs that are not open are read only now and then
      void refreshLabels().catch(() => undefined);
    }
  }

  function closeMenu() {
    menu = null;
    back?.focus();
  }

  // The label of an open menu was deleted from elsewhere: the menu closes as it would on Escape.
  $effect(() => {
    if (menu && shelf.labels && !menuLabel) {
      closeMenu();
    }
  });

  function show(next: Dialog) {
    name = next.kind === "rename" ? next.label.name : "";
    r18 = false;
    problem = null;
    dialog = next;
  }

  /** Closes the dialog. The window gives the focus back to what opened it. */
  function closeDialog() {
    dialog = null;
  }

  function endPress() {
    if (press) {
      window.clearTimeout(press.timer);
      press = null;
    }
  }

  function onpointerdown(event: PointerEvent, label: Label) {
    pressed = false;
    endPress();
    if (event.pointerType === "mouse") {
      return;
    }
    press = {
      x: event.clientX,
      y: event.clientY,
      timer: window.setTimeout(() => {
        press = null;
        pressed = true;
        openMenu(label);
      }, LONG_PRESS_MS),
    };
  }

  function onpointermove(event: PointerEvent) {
    if (
      press &&
      Math.hypot(event.clientX - press.x, event.clientY - press.y) >
        LONG_PRESS_SLOP
    ) {
      endPress();
    }
  }

  function onkeydown(event: KeyboardEvent, label: Label, index: number) {
    if (
      event.key === "ContextMenu" ||
      (event.key === "F10" && event.shiftKey)
    ) {
      event.preventDefault();
      openMenu(label);
      return;
    }
    const labels = shelf.labels ?? [];
    const to = stepTab(index, labels.length, event.key);
    if (to !== null) {
      event.preventDefault();
      tab(labels[to].id)?.focus();
    }
  }

  /** Makes a change and reads the labels again. Answers whether it was made; if not, `problem` says why. */
  async function make(change: () => Promise<unknown>): Promise<boolean> {
    busy = true;
    problem = null;
    try {
      await change();
      await refreshLabels();
      return true;
    } catch (error) {
      problem =
        error instanceof Refused
          ? labelProblem(error.error, error.message)
          : "できませんでした。もう一度試してください";
      await refreshLabels().catch(() => undefined);
      return false;
    } finally {
      busy = false;
    }
  }

  async function add() {
    let made: Label | undefined;
    const done = await make(async () => {
      made = await addLabel(name, r18);
    });
    if (done) {
      closeDialog();
      if (made) {
        select(made.id);
      }
    }
  }

  /** A change made from the dialog: a refusal is told there. */
  async function save(label: Label, change: { name?: string; r18?: boolean }) {
    if (await make(() => changeLabel(label.id, change))) {
      closeDialog();
    }
  }

  /** A change made straight from the menu: a refusal opens a dialog that tells it. */
  async function straight(change: () => Promise<unknown>) {
    if (!(await make(change))) {
      dialog = { kind: "failed" };
    }
  }

  function items(label: Label): MenuItem[] {
    const unplayable = previewBlock(label);
    const list: MenuItem[] = [
      {
        text: "動画をつなぐ",
        note: unplayable ?? undefined,
        disabled: unplayable !== null,
        onselect: () => askPreview(label.id),
      },
      {
        text: "名前を変える",
        onselect: () => show({ kind: "rename", label }),
      },
    ];
    if (label.id === DEFAULT_LABEL) {
      return list;
    }
    list.push(
      label.r18
        ? {
            text: "普通のラベルにする",
            onselect: () => show({ kind: "open", label }),
          }
        : {
            text: "R18 にする",
            onselect: () =>
              void straight(() => changeLabel(label.id, { r18: true })),
          },
      label.jobs > 0
        ? {
            text: "消す",
            note: "動画が残っています",
            disabled: true,
            onselect: () => undefined,
          }
        : {
            text: "消す",
            onselect: () => void straight(() => removeLabel(label.id)),
          },
    );
    return list;
  }
</script>

<svelte:window onresize={look} />

<div class="labels">
  <div
    class="strip"
    class:before={hidden.before}
    class:after={hidden.after}
    role="tablist"
    aria-label="ラベル"
    bind:this={strip}
    use:sideways
    onscroll={look}
  >
    {#each shelf.labels ?? [] as label, index (label.id)}
      <button
        class="tab"
        type="button"
        role="tab"
        id={`tab-${label.id}`}
        aria-selected={label.id === shelf.current}
        aria-controls="panel"
        aria-haspopup="menu"
        tabindex={label.id === shelf.current ? 0 : -1}
        onclick={() => open(label)}
        oncontextmenu={(event) => {
          event.preventDefault();
          openMenu(label);
        }}
        onkeydown={(event) => onkeydown(event, label, index)}
        onpointerdown={(event) => onpointerdown(event, label)}
        {onpointermove}
        onpointerup={endPress}
        onpointercancel={endPress}
      >
        <span class="name">{label.name}</span>
        {#if label.r18}
          <span class="r18-mark">R18</span>
        {/if}
        {#if zoneWarning(label)}
          {@const warning = zoneWarning(label)}
          <span class="unzoned" role="img" aria-label={warning} title={warning}>
            <Icon name="alert-triangle" />
          </span>
        {/if}
      </button>
    {/each}
  </div>
  {#if shelf.labels}
    <button
      class="icon-btn add"
      type="button"
      aria-label="ラベルを足す"
      title="ラベルを足す"
      onclick={() => show({ kind: "add" })}
    >
      <Icon name="plus" />
    </button>
  {/if}
</div>

{#if menu && menuLabel}
  <Menu
    label={`ラベル「${menuLabel.name}」`}
    x={menu.x}
    y={menu.y}
    items={items(menuLabel)}
    onclose={closeMenu}
  />
{/if}

{#if dialog?.kind === "add"}
  <Modal title="ラベルを足す" onclose={closeDialog}>
    <form
      class="label-form"
      onsubmit={(event) => {
        event.preventDefault();
        void add();
      }}
    >
      <input
        type="text"
        aria-label="ラベルの名前"
        placeholder="名前"
        maxlength="24"
        data-autofocus
        bind:value={name}
      />
      <select
        aria-label="種類"
        title="R18 のラベルの動画は、そのラベルを選んだ時にだけ出ます"
        bind:value={r18}
      >
        <option value={false}>普通</option>
        <option value={true}>R18</option>
      </select>
      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
      <div class="actions">
        <button class="btn" type="submit" disabled={busy}>足す</button>
      </div>
    </form>
  </Modal>
{:else if dialog?.kind === "rename"}
  {@const label = dialog.label}
  <Modal title="名前を変える" onclose={closeDialog}>
    <form
      class="label-form"
      onsubmit={(event) => {
        event.preventDefault();
        void save(label, { name });
      }}
    >
      <input
        type="text"
        aria-label="ラベルの名前"
        placeholder="名前"
        maxlength="24"
        data-autofocus
        bind:value={name}
      />
      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
      <div class="actions">
        <button class="btn" type="submit" disabled={busy}>変える</button>
      </div>
    </form>
  </Modal>
{:else if dialog?.kind === "open"}
  {@const label = dialog.label}
  <Modal title="普通のラベルにする" onclose={closeDialog}>
    <p class="confirm">
      「{label.name}」の動画が、ラベルを選ばない一覧にも出るようになります。
    </p>
    {#if problem}
      <p class="problem" role="alert">{problem}</p>
    {/if}
    <div class="actions">
      <button class="btn" type="button" data-autofocus onclick={closeDialog}>
        やめる
      </button>
      <button
        class="btn"
        type="button"
        disabled={busy}
        onclick={() => void save(label, { r18: false })}
      >
        普通にする
      </button>
    </div>
  </Modal>
{:else if dialog?.kind === "failed"}
  <Modal title="できませんでした" onclose={closeDialog}>
    <p class="problem" role="alert">{problem}</p>
    <div class="actions">
      <button class="btn" type="button" data-autofocus onclick={closeDialog}>
        閉じる
      </button>
    </div>
  </Modal>
{/if}

<style lang="sass">
  .labels
    display: flex
    flex: 1 1 0
    align-items: center
    align-self: stretch
    min-width: 0

  // Only this row moves sideways when the tabs do not fit; the page never does.
  .strip
    display: flex
    align-self: stretch
    min-width: 0
    overflow-x: auto
    scrollbar-width: none
    // where tabs are out of sight the row fades out
    --fade-before: 0px
    --fade-after: 0px
    mask-image: linear-gradient(to right, transparent, #000 var(--fade-before), #000 calc(100% - var(--fade-after)), transparent)

    &.before
      --fade-before: 24px

    &.after
      --fade-after: 24px

  .tab
    display: flex
    flex-shrink: 0
    align-items: center
    gap: var(--sp-1)
    max-width: 14em
    padding: 0 var(--sp-3)
    border: none
    background: transparent
    color: var(--c-muted)
    font-size: var(--fs-md)
    font-weight: 500
    white-space: nowrap
    cursor: pointer
    user-select: none
    -webkit-touch-callout: none

    &:hover
      background: var(--c-hover-1)

    &[aria-selected="true"]
      color: var(--c-on-surface)
      box-shadow: inset 0 -2px 0 var(--c-accent)

    // the row clips what lies outside it
    &:focus-visible
      outline-offset: -2px

  .name
    overflow: hidden
    text-overflow: ellipsis

  // the depot did not make its label of the name R18 yet
  .unzoned
    display: inline-flex
    flex-shrink: 0
    color: var(--c-danger)

  .add
    flex-shrink: 0

  .label-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  input, select
    width: 100%
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit

    &::placeholder
      color: var(--c-muted)

  .confirm
    margin: 0 0 var(--sp-4)
    font-size: var(--fs-sm)

  .problem
    margin: 0 0 var(--sp-3)
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .label-form .problem
    margin: 0

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
