<script lang="ts">
  import { depositToImageDesk, type Deposited, type Handed } from "./api";
  import { depositTrouble } from "./deposit";
  import Modal from "./Modal.svelte";

  let {
    handed,
    preview,
    what,
    onclose,
  }: {
    /** The picture handed in: a frame drawn of a video, the still of a take, or an asset. */
    handed: Handed;
    /** Where the picture is shown from. */
    preview: string;
    /** What the picture is, in a few words: shown under it. */
    what: string;
    onclose: () => void;
  } = $props();

  /** The most image-desk takes of what is asked, in characters. */
  const NOTE_MOST = 500;

  let note = $state("");
  let sending = $state(false);
  let done = $state<Deposited | null>(null);
  let trouble = $state<{ text: string; detail: string } | null>(null);

  async function send(event: SubmitEvent) {
    event.preventDefault();
    if (sending || !note.trim()) {
      return;
    }
    sending = true;
    trouble = null;
    try {
      done = await depositToImageDesk(handed, note);
    } catch (error) {
      trouble = depositTrouble(error);
    } finally {
      sending = false;
    }
  }
</script>

<Modal title="image-desk へ預ける" {onclose}>
  <form class="deposit" onsubmit={send}>
    <figure class="picture">
      <img src={preview} alt={what} />
      <figcaption>{what}</figcaption>
    </figure>
    {#if done}
      <p class="done" role="status">
        image-desk の受信箱へ預けました。image-desk で開いて受け取れます。
      </p>
      <div class="actions">
        <button class="btn" type="button" data-autofocus onclick={onclose}>
          閉じる
        </button>
      </div>
    {:else}
      <label class="field">
        <span>してほしい事</span>
        <textarea
          bind:value={note}
          rows="3"
          maxlength={NOTE_MOST}
          required
          disabled={sending}
          placeholder="例：背景を消す・空を夕焼けにする"
          data-autofocus></textarea>
      </label>
      {#if trouble}
        <div class="problem" role="alert">
          <p>{trouble.text}</p>
          {#if trouble.detail}
            <p class="detail">{trouble.detail}</p>
          {/if}
        </div>
      {/if}
      <div class="actions">
        <button class="btn" type="button" onclick={onclose}>やめる</button>
        <button
          class="btn primary"
          type="submit"
          disabled={sending || !note.trim()}
        >
          {sending ? "預けています…" : "預ける"}
        </button>
      </div>
    {/if}
  </form>
</Modal>

<style lang="sass">
  .deposit
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  // The picture handed in, small, with what it is under it.
  .picture
    display: flex
    flex-direction: column
    align-items: center
    gap: var(--sp-1)
    margin: 0

    img
      max-width: 100%
      max-height: 200px
      border-radius: var(--radius-sm)
      object-fit: contain

    figcaption
      color: var(--c-muted)
      font-size: var(--fs-sm)
      overflow-wrap: anywhere

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    color: var(--c-muted)
    font-size: var(--fs-sm)

    textarea
      padding: var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-md)
      resize: vertical

  .done
    margin: 0
    font-size: var(--fs-sm)

  .problem
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

    p
      margin: 0

    .detail
      margin-top: var(--sp-1)
      overflow-wrap: anywhere

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)

  .btn.primary
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-on-accent)
    font-weight: 600

    &:hover:not(:disabled)
      background: var(--c-accent)
      filter: brightness(1.08)
</style>
