<script lang="ts" module>
  import type { Job, Take } from "./api";

  /** What a window of templates is for: to keep a take of a still as one, or to tidy them. */
  export type TemplateAsk =
    { kind: "save"; job: Job; take: Take } | { kind: "tidy" };
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";

  import {
    addTemplate,
    addTemplatePictures,
    arrangeTemplatePictures,
    arrangeTemplates,
    changeTemplate,
    removeTemplate,
    removeTemplatePicture,
    type Picture,
    type Template,
  } from "./api";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import { moved } from "./order";
  import Picker from "./Picker.svelte";
  import {
    keepTemplates,
    refreshTemplates,
    shelf,
    templatesHere,
  } from "./shelf.svelte";
  import {
    firstName,
    NAME_MAX,
    pictureRoom,
    pictureSources,
    templateProblem,
  } from "./templates";
  import { images, thumbName, type Pick } from "./view";

  let {
    label,
    asked,
    onclose,
  }: {
    /** The label the templates are kept under: that of the tab the window was opened under. */
    label: string;
    asked: TemplateAsk;
    onclose: () => void;
  } = $props();

  /** The image models on offer, by their names. */
  const models = $derived(
    (shelf.info?.image_models ?? []).map((model) => model.name),
  );

  let busy = $state(false);
  /** Where a change waits for the ones before it: they are sent one after the other, so that each is made on what the one before made. */
  let line: Promise<unknown> = Promise.resolve();
  let problem = $state<string | null>(null);
  let box = $state<HTMLElement | undefined>();
  const list = $derived(templatesHere());
  /** The template whose removal is to be made sure of. */
  let removing = $state<Template | null>(null);

  const saving = $derived(asked.kind === "save" ? asked : null);
  // what the window that keeps a take starts with
  const first = untrack(() => {
    const kept = asked.kind === "save" ? asked : null;
    return {
      name: firstName(kept?.job.instruction ?? ""),
      prompt: kept?.take.prompt ?? "",
      model: kept?.take.image_model?.name ?? "",
    };
  });
  let name = $state(first.name);
  let prompt = $state(first.prompt);
  let model = $state(first.model);

  /** Makes a change, after those before it, and keeps the templates it answers with. Answers whether it was made; if not, `problem` says why, and the templates are read again. `change` answers `null` for a change there is nothing left to make. */
  function make(
    change: () => Promise<Template[] | null> | null,
  ): Promise<boolean> {
    const made = line.then(async () => {
      busy = true;
      problem = null;
      try {
        const answer = await change();
        if (answer) {
          keepTemplates(label, answer);
        }
        return answer !== null;
      } catch (error) {
        const why = templateProblem(error);
        await refreshTemplates().catch(() => undefined);
        problem = why;
        return false;
      } finally {
        busy = false;
      }
    });
    line = made;
    return made;
  }

  /** Keeps the take as a template: with the prompt and the model it was made with, unless they were changed here. */
  async function save() {
    if (!saving) {
      return;
    }
    const taken = {
      job: saving.job.id,
      take: saving.take.n,
      name,
      ...(prompt === first.prompt ? {} : { prompt }),
      ...(model === first.model ? {} : { model }),
    };
    if (await make(() => addTemplate(label, taken))) {
      onclose();
    }
  }

  /** Gives a template another name, prompt or model, once the field is left changed. */
  function change(
    template: Template,
    to: { name?: string; prompt?: string; model?: string },
  ) {
    void make(() => changeTemplate(label, template.id, to));
  }

  /** The button `what` of the template at `n` (from 0), in this window. */
  const button = (n: number, what: "up" | "down" | "remove") =>
    box?.querySelector<HTMLButtonElement>(`#template-${n}-${what}`) ?? null;

  /** Puts a template one place up or down, from where it is once the changes before are made; the focus goes along with it. */
  async function move(template: Template, by: -1 | 1) {
    let to = -1;
    const done = await make(() => {
      const ids = list.map((one) => one.id);
      const from = ids.indexOf(template.id);
      to = from + by;
      return from === -1 || to < 0 || to >= ids.length
        ? null
        : arrangeTemplates(label, moved(ids, from, to));
    });
    if (done) {
      await tick();
      const same = button(to, by < 0 ? "up" : "down");
      (same?.disabled ? button(to, by < 0 ? "down" : "up") : same)?.focus();
    }
  }

  /** Where the focus goes once the template at `n` is gone: to the one that took its place, to the one before it, or to the window. */
  function after(n: number): HTMLElement | null {
    return (
      button(n, "remove") ??
      button(n - 1, "remove") ??
      box
        ?.closest('[role="dialog"]')
        ?.querySelector<HTMLElement>(".modal-head button") ??
      null
    );
  }

  /** Removes the template that was made sure of. */
  async function remove(template: Template) {
    const n = list.indexOf(template);
    removing = null;
    if (await make(() => removeTemplate(label, template.id))) {
      await tick();
      after(n)?.focus();
    }
  }

  /** The numbers the prompt calls the reference pictures by: after the picture to change, which is 1. */
  const numbered = (refs: Picture[]) =>
    refs.map((picture, n) => ({ picture, n: n + 2 }));

  /** How many pictures a still takes, the one it changes among them. */
  const most = $derived(shelf.info?.max_still_pictures ?? 8);
  /** The template the picture window adds pictures to, and the one the file dialog does. */
  let picking = $state<Template | null>(null);
  let filing: Template | null = null;
  let fileInput = $state<HTMLInputElement | undefined>();
  /** The picture of a template being dragged to another place: the template's id, and where it was. */
  let dragging = $state<{ id: string; from: number } | null>(null);
  /** The template whose pictures files are dragged over. */
  let dropping = $state<string | null>(null);

  /** The element of id `id` in this window. */
  const byId = (id: string) =>
    box?.querySelector<HTMLButtonElement>(`#${id}`) ?? null;
  /** The button that adds pictures to the template at `t`, the picture `n` (from 0) of it, and the one that takes that picture out. */
  const adder = (t: number) => byId(`template-${t}-add`);
  const grip = (t: number, n: number) => byId(`template-${t}-ref-${n}`);
  const unpin = (t: number, n: number) => byId(`template-${t}-ref-${n}-remove`);

  /** Adds `picks` to template `template`. When its button cannot add more, the focus that was on it, or nowhere, goes to its last picture. */
  async function addPictures(template: Template, picks: Pick[]) {
    const sent = pictureSources(picks);
    if (sent.length === 0) {
      return;
    }
    const added = await make(() =>
      addTemplatePictures(label, template.id, sent),
    );
    if (!added) {
      return;
    }
    await tick();
    const t = list.findIndex((one) => one.id === template.id);
    const button = adder(t);
    const lost =
      document.activeElement === button ||
      document.activeElement === document.body;
    if (button?.disabled && lost) {
      grip(t, (list[t]?.refs.length ?? 1) - 1)?.focus();
    }
  }

  const fromFiles = (files: File[]): Pick[] =>
    files.map((file) => ({ kind: "file", file, url: "" }));

  /** Adds pictures to `template`: from the picture window, or from files when the desk has no depot. */
  function choose(template: Template) {
    if (shelf.info?.depot) {
      picking = template;
    } else {
      openFiles(template, 0);
    }
  }

  /** Opens the file dialog for `template`, which takes `taken` pictures besides those it has. */
  function openFiles(template: Template, taken: number) {
    filing = template;
    if (fileInput) {
      fileInput.multiple = pictureRoom(template.refs, most) - taken > 1;
      fileInput.click();
    }
  }

  /** The window closes, the pictures marked in it go in, and the user turns to files. */
  function filesInstead(marked: Pick[]) {
    const template = picking;
    picking = null;
    if (template) {
      void addPictures(template, marked);
      openFiles(template, marked.length);
    }
  }

  function picked(picks: Pick[]) {
    const template = picking;
    picking = null;
    if (template) {
      void addPictures(template, picks);
    }
  }

  function onfilechange() {
    const template = filing;
    const files = Array.from(fileInput?.files ?? []);
    filing = null;
    if (fileInput) {
      fileInput.value = "";
    }
    // as many as it takes once the pictures sent before are in
    const now = list.find((one) => one.id === template?.id);
    if (now) {
      const room = pictureRoom(now.refs, most);
      void addPictures(now, fromFiles(files.slice(0, room)));
    }
  }

  /** Files dropped on the pictures of a template, or pasted on its button. */
  function given(template: Template, handed: DataTransfer | null) {
    const files = images(handed, true);
    if (files.length > 0) {
      const room = pictureRoom(template.refs, most);
      void addPictures(template, fromFiles(files.slice(0, room)));
    }
    return files.length > 0;
  }

  /** Takes picture `n` out of template `t`: the focus goes to the one that took its place, or to the button that adds. */
  async function removePicture(t: number, template: Template, n: number) {
    const file = template.refs[n]?.file;
    if (
      file &&
      (await make(() => removeTemplatePicture(label, template.id, file)))
    ) {
      await tick();
      (unpin(t, n) ?? adder(t))?.focus();
    }
  }

  /** Puts picture `from` of template `t` at `to`; the focus goes along with it. */
  async function movePicture(
    t: number,
    template: Template,
    from: number,
    to: number,
  ) {
    const files = template.refs.map((picture) => picture.file);
    if (to < 0 || to >= files.length || to === from) {
      return;
    }
    if (
      await make(() =>
        arrangeTemplatePictures(label, template.id, moved(files, from, to)),
      )
    ) {
      await tick();
      grip(t, to)?.focus();
    }
  }
</script>

{#snippet pictures(refs: Picture[], src: (file: string) => string)}
  {#if refs.length > 0}
    <ul class="refs" aria-label="設定画">
      {#each numbered(refs) as { picture, n } (picture.file)}
        <li>
          <img src={src(thumbName(picture.file))} alt={`設定画 ${n}`} />
          <span class="n" aria-hidden="true">{n}</span>
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet editable(template: Template, t: number, at: string)}
  {@const room = pictureRoom(template.refs, most)}
  <ul
    class="refs"
    class:dropping={dropping === template.id}
    aria-label={`${at}の設定画`}
    ondragover={(event) => {
      if (!dragging && event.dataTransfer?.types.includes("Files")) {
        event.preventDefault();
        dropping = template.id;
      }
    }}
    ondragleave={() => (dropping = null)}
    ondrop={(event) => {
      dropping = null;
      if (!dragging && given(template, event.dataTransfer)) {
        event.preventDefault();
      }
    }}
  >
    {#each numbered(template.refs) as { picture, n } (picture.file)}
      {@const k = n - 2}
      <li
        ondragover={(event) => {
          if (dragging?.id === template.id) {
            event.preventDefault();
          }
        }}
        ondrop={(event) => {
          const from = dragging;
          if (from?.id === template.id) {
            event.preventDefault();
            dragging = null;
            void movePicture(t, template, from.from, k);
          }
        }}
      >
        <button
          class="grip"
          type="button"
          id={`template-${t}-ref-${k}`}
          draggable="true"
          aria-label={`設定画 ${n}`}
          title={`設定画 ${n}（つかむか左右の矢印キーで並べ替え）`}
          ondragstart={() => (dragging = { id: template.id, from: k })}
          ondragend={() => (dragging = null)}
          onkeydown={(event) => {
            const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
            if (by !== undefined) {
              event.preventDefault();
              void movePicture(t, template, k, k + by);
            }
          }}
        >
          <img
            src={`/api/labels/${label}/templates/${template.id}/pictures/${thumbName(picture.file)}`}
            alt=""
          />
          <span class="n" aria-hidden="true">{n}</span>
        </button>
        <button
          class="icon-btn remove"
          type="button"
          id={`template-${t}-ref-${k}-remove`}
          aria-label={`設定画 ${n}を外す`}
          title="外す"
          onclick={() => void removePicture(t, template, k)}
        >
          <Icon name="x" />
        </button>
      </li>
    {/each}
    <li>
      <button
        class="icon-btn add"
        type="button"
        id={`template-${t}-add`}
        aria-label={`${at}に設定画を足す`}
        title={room > 0
          ? "設定画を足す（落とす・貼り付けでも入れられます）"
          : `設定画は元画像と合わせて ${most} 枚までです`}
        disabled={room === 0}
        onclick={() => choose(template)}
        onpaste={(event) => {
          if (given(template, event.clipboardData)) {
            event.preventDefault();
          }
        }}
      >
        <Icon name="image-plus" />
      </button>
    </li>
  </ul>
{/snippet}

{#snippet choices(current: string | null, offered: boolean)}
  {#if current !== null && !offered}
    <option value={current}>{current}（今は選べないモデル）</option>
  {/if}
  {#each models as one (one)}
    <option value={one}>{one}</option>
  {/each}
{/snippet}

{#if saving}
  {@const { job } = saving}
  <Modal title="調整テンプレートとして保存" wide {onclose}>
    <form
      class="save"
      onsubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <label class="field">
        <span>名前</span>
        <input
          type="text"
          required
          maxlength={NAME_MAX}
          data-autofocus
          bind:value={name}
        />
      </label>
      <label class="field">
        <span>モデル</span>
        <select bind:value={model}>
          {@render choices(first.model, models.includes(first.model))}
        </select>
      </label>
      <label class="field">
        <span>prompt</span>
        <textarea rows="4" bind:value={prompt}></textarea>
      </label>
      {@render pictures(
        job.pictures.refs,
        (file) => `/api/jobs/${job.id}/pictures/${file}`,
      )}
      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
      <div class="actions">
        <button class="btn" type="submit" disabled={busy}>保存</button>
      </div>
    </form>
  </Modal>
{:else}
  <Modal title="調整テンプレートを整理" wide {onclose}>
    <div class="tidy" bind:this={box}>
      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
      {#if list.length === 0}
        <p class="none">
          調整テンプレートはまだありません。出来た静止画の札の「調整テンプレートとして保存」で足せます。
        </p>
      {:else}
        <ol class="templates">
          {#each list as template, n (template.id)}
            {@const at = `${n + 1} 番目`}
            <li>
              <!-- one line, which a long name wraps in on a narrow window -->
              <textarea
                class="name"
                rows="1"
                value={template.name}
                aria-label={`${at}の名前`}
                maxlength={NAME_MAX}
                onkeydown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                  }
                }}
                onchange={(event) =>
                  change(template, { name: event.currentTarget.value })}
              ></textarea>
              <span class="ops">
                <button
                  class="icon-btn"
                  type="button"
                  id={`template-${n}-up`}
                  aria-label={`${at}を上へ`}
                  title="上へ"
                  disabled={n === 0}
                  onclick={() => void move(template, -1)}
                >
                  <Icon name="chevron-up" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  id={`template-${n}-down`}
                  aria-label={`${at}を下へ`}
                  title="下へ"
                  disabled={n === list.length - 1}
                  onclick={() => void move(template, 1)}
                >
                  <Icon name="chevron-down" />
                </button>
                <button
                  class="icon-btn danger"
                  type="button"
                  id={`template-${n}-remove`}
                  aria-label={`${at}を消す`}
                  title="消す"
                  onclick={() => (removing = template)}
                >
                  <Icon name="trash" />
                </button>
              </span>
              <select
                class="model"
                aria-label={`${at}のモデル`}
                value={template.model ?? ""}
                onchange={(event) =>
                  change(template, { model: event.currentTarget.value })}
              >
                {@render choices(template.model, template.offered)}
              </select>
              <textarea
                class="prompt"
                rows="1"
                value={template.prompt}
                aria-label={`${at}の prompt`}
                onchange={(event) =>
                  change(template, { prompt: event.currentTarget.value })}
              ></textarea>
              {@render editable(template, n, at)}
            </li>
          {/each}
        </ol>
      {/if}
    </div>
  </Modal>
{/if}

{#if picking && shelf.info?.depot}
  {@const template = picking}
  <Picker
    title="設定画を足す"
    room={pictureRoom(template.refs, most)}
    stocks
    labels={shelf.labels ?? []}
    current={label}
    instead={() => adder(list.findIndex((one) => one.id === template.id))}
    onfiles={filesInstead}
    onpaste={(marked, files) => picked([...marked, ...fromFiles(files)])}
    onpick={picked}
    onclose={() => (picking = null)}
  />
{/if}

<input
  class="file"
  type="file"
  accept="image/png,image/jpeg,image/webp"
  aria-label="調整テンプレートの設定画のファイル"
  tabindex="-1"
  bind:this={fileInput}
  onchange={onfilechange}
/>

{#if removing}
  {@const template = removing}
  <Modal
    title="調整テンプレートを消す"
    instead={() => after(list.indexOf(template))}
    onclose={() => (removing = null)}
  >
    <p class="confirm">
      「{template.name}」を消します。prompt と設定画は元に戻せません。
    </p>
    <div class="actions">
      <button
        class="btn"
        type="button"
        data-autofocus
        onclick={() => (removing = null)}
      >
        やめる
      </button>
      <button
        class="btn danger"
        type="button"
        onclick={() => void remove(template)}
      >
        消す
      </button>
    </div>
  </Modal>
{/if}

<style lang="sass">
  .save
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    font-size: var(--fs-sm)
    color: var(--c-muted)

  input, textarea, select
    width: 100%
    min-width: 0
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit

  textarea
    resize: none
    line-height: 1.6
    // as tall as what is written
    field-sizing: content
    overflow-wrap: anywhere

  .templates
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    margin: 0
    padding: 0
    list-style: none

  // the name and what is done to the template on one line, its model, prompt and pictures
  // under them
  .templates > li
    display: grid
    grid-template-columns: minmax(0, 1fr) auto
    gap: var(--sp-1) var(--sp-2)
    padding-bottom: var(--sp-3)
    border-bottom: 1px solid var(--c-border)

  .templates > li:last-child
    padding-bottom: 0
    border-bottom: none

  .ops
    display: flex
    gap: var(--sp-1)

  .icon-btn:disabled
    cursor: default
    opacity: .5

  .model, .prompt, .refs
    grid-column: 1 / 3

  // the reference pictures, small, each with the number the prompt calls it by
  .refs
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin: 0
    padding: 0
    border-radius: var(--radius-sm)
    list-style: none

    li
      position: relative
      display: block
      padding: 0
      border: none

    img
      display: block
      width: 48px
      height: 48px
      object-fit: cover
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)

    .n
      position: absolute
      left: 2px
      bottom: 2px
      padding: 0 var(--sp-1)
      border-radius: var(--radius-sm)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font-size: var(--fs-xs)
      line-height: 1.4

  // files may be dropped here
  .refs.dropping
    outline: 1px solid var(--c-accent)
    background: var(--c-accent-subtle)

  .grip
    display: block
    padding: 0
    border: none
    border-radius: var(--radius-sm)
    background: none
    cursor: grab

  .add
    width: 48px
    height: 48px
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-sm)

  // drawn over the picture: white on the scrim, whatever the picture's colours
  .remove
    position: absolute
    top: 0
    right: 0
    width: 20px
    height: 20px
    padding: 0
    border-radius: 0 var(--radius-sm) 0 var(--radius-sm)
    background: var(--c-scrim)
    color: #fff
    font-size: 11px

  .remove:hover
    background: var(--c-scrim)

  .file
    display: none


  .none
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .problem
    margin: 0 0 var(--sp-3)
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .save .problem
    margin: 0

  .confirm
    margin: 0 0 var(--sp-4)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
