<script lang="ts">
  import type { Job } from "./api";
  import Icon from "./Icon.svelte";
  import { status, thumbName, when } from "./view";

  let {
    job,
    now,
    usual,
    onagain,
    onedit,
    oncancel,
    ondelete,
  }: {
    job: Job;
    /** The time, in seconds since the epoch. */
    now: number;
    /** How long a video of this length usually takes to generate. */
    usual: number | null;
    /** Order the same thing once more. */
    onagain: () => void;
    /** Put the job's words (or its written prompt) back into the form. */
    onedit: (words: "instruction" | "prompt") => void;
    oncancel: () => void;
    ondelete: () => void;
  } = $props();

  const state = $derived(status(job, now, usual));
  const finished = $derived(
    ["done", "failed", "cancelled"].includes(job.phase),
  );
  const pictures = $derived(
    [
      job.pictures.first && {
        label: "最初の絵",
        file: job.pictures.first.file,
      },
      job.pictures.last && { label: "最後の絵", file: job.pictures.last.file },
      ...job.pictures.refs.map((picture, n) => ({
        label: `設定画 ${n + 1}`,
        file: picture.file,
      })),
    ].filter((picture) => picture !== null),
  );
</script>

<li class="job" data-phase={job.phase}>
  {#if job.phase === "done"}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      class={job.shape}
      src={`/api/jobs/${job.id}/video`}
      controls
      loop
      playsinline
      preload="metadata"
    ></video>
  {/if}

  <div class="body">
    {#if state.text}
      <p
        class="state-line"
        class:danger={state.tone === "danger"}
        class:busy={state.tone === "busy"}
        role="status"
      >
        {#if state.tone === "busy"}
          <span class="spinner" aria-hidden="true"></span>
        {:else if state.tone === "danger"}
          <Icon name="alert-triangle" />
        {/if}
        <span>{state.text}</span>
      </p>
    {/if}

    <p class="words">{job.instruction}</p>
    {#if !finished && job.gist}
      <p class="gist">{job.gist}</p>
    {/if}

    <div class="foot">
      <span class="meta">
        {when(job.created_unix, new Date(now * 1000))}・{job.seconds} 秒
      </span>
      {#each pictures as picture (picture.file)}
        <img
          class="used"
          src={`/api/jobs/${job.id}/pictures/${thumbName(picture.file)}`}
          alt={picture.label}
          title={picture.label}
        />
      {/each}
      <span class="actions">
        {#if finished}
          <button
            class="icon-btn"
            type="button"
            aria-label="同じ内容でもう一度作る"
            title="同じ内容でもう一度作る"
            onclick={onagain}
          >
            <Icon name="refresh-cw" />
          </button>
          <button
            class="icon-btn"
            type="button"
            aria-label="直して作る"
            title="直して作る"
            onclick={() => onedit("instruction")}
          >
            <Icon name="pencil" />
          </button>
          <button
            class="icon-btn"
            type="button"
            aria-label="消す"
            title="消す"
            onclick={ondelete}
          >
            <Icon name="trash" />
          </button>
        {:else}
          <button class="btn" type="button" onclick={oncancel}>止める</button>
        {/if}
      </span>
    </div>

    {#if job.failure || job.prompt || job.gist}
      <details>
        <summary>詳しく</summary>
        {#if job.failure}
          <p class="reason">{job.failure.message}</p>
        {/if}
        {#if finished && job.gist}
          <p class="said">{job.gist}</p>
        {/if}
        {#if job.prompt}
          <pre>{job.prompt}</pre>
          <div class="detail-foot">
            <span class="meta">seed {job.seed}</span>
            {#if finished}
              <button
                class="btn"
                type="button"
                onclick={() => onedit("prompt")}
              >
                この prompt を直して作る
              </button>
            {/if}
          </div>
        {/if}
      </details>
    {/if}
  </div>
</li>

<style lang="sass">
  .job
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    overflow: hidden

  video
    display: block
    width: 100%
    max-height: 70vh
    background: #000

    &.wide
      aspect-ratio: 16 / 9

    &.tall
      aspect-ratio: 9 / 16

    &.square
      aspect-ratio: 1

  .body
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-3)

  p
    margin: 0

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

    .spinner
      flex-shrink: 0
      margin-right: 0

    &.busy
      color: var(--c-on-surface)

    &.danger
      color: var(--c-danger)

  .words
    overflow-wrap: anywhere
    font-size: var(--fs-md)
    line-height: 1.5

  .gist
    overflow-wrap: anywhere
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .foot
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .meta
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

  .used
    width: 48px
    height: 30px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    object-fit: cover

  .actions
    display: flex
    gap: var(--sp-1)
    margin-left: auto

  details
    color: var(--c-muted)
    font-size: var(--fs-sm)

    summary
      width: fit-content
      cursor: pointer

  .reason
    margin-top: var(--sp-2)
    overflow-wrap: anywhere
    color: var(--c-danger)

  .said
    margin-top: var(--sp-2)
    overflow-wrap: anywhere

  pre
    margin: var(--sp-2) 0 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-family: inherit
    font-size: var(--fs-xs)
    line-height: 1.6
    white-space: pre-wrap
    overflow-wrap: anywhere

  .detail-foot
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    margin-top: var(--sp-2)
</style>
