<script lang="ts" module>
  export interface SpeechPick {
    ref: string;
    audioUrl: string;
    label: string;
    durationSecs?: number;
    text?: string;
    character?: string;
    voiceId?: number;
  }
</script>

<script lang="ts">
  import { onDestroy } from "svelte";

  import {
    Refused,
    fetchVoiceGenerations,
    fetchVoiceVoices,
    synthesizeVoiceSpeech,
    voiceGenerationAudioUrl,
    voiceSampleAudioUrl,
    type VoiceGeneration,
    type VoiceItem,
    type VoiceSpeechResult,
  } from "./api";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import {
    SPEED_PRESETS,
    filterVoiceGenerations,
    formatDurationSecs,
    voiceDisplayName,
  } from "./speech";

  let {
    initialText = "",
    initialVoiceId,
    onpick,
    onclose,
  }: {
    initialText?: string;
    initialVoiceId?: number;
    onpick: (pick: SpeechPick) => void;
    onclose: () => void;
  } = $props();

  type Tab = "create" | "history";

  let tab = $state<Tab>("create");
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let voices = $state<VoiceItem[]>([]);
  let generations = $state<VoiceGeneration[]>([]);

  let selectedVoiceId = $state<number | null>(null);
  let lineText = $state("");
  let speed = $state<number>(1.0);
  let generating = $state(false);
  let generateError = $state<string | null>(null);
  let generated = $state<VoiceSpeechResult | null>(null);
  let initialized = $state(false);

  let favoriteOnly = $state(false);
  let filterVoiceId = $state<number | null>(null);

  let playingUrl = $state<string | null>(null);
  let previewAudio: HTMLAudioElement | null = null;

  const selectedVoice = $derived(
    voices.find((voice) => voice.id === selectedVoiceId) ?? null,
  );
  const filteredGenerations = $derived(
    filterVoiceGenerations(generations, {
      favoriteOnly,
      voiceId: filterVoiceId,
    }),
  );

  function stopAudio() {
    if (previewAudio) {
      previewAudio.pause();
      previewAudio.currentTime = 0;
      previewAudio = null;
    }
    playingUrl = null;
  }

  function togglePlay(url: string) {
    if (playingUrl === url) {
      stopAudio();
      return;
    }
    stopAudio();
    const audio = new Audio(url);
    previewAudio = audio;
    playingUrl = url;
    audio.addEventListener("ended", () => {
      if (playingUrl === url) {
        playingUrl = null;
        previewAudio = null;
      }
    });
    audio.addEventListener("error", () => {
      if (playingUrl === url) {
        playingUrl = null;
        previewAudio = null;
      }
    });
    void audio.play().catch(() => {
      if (playingUrl === url) {
        playingUrl = null;
        previewAudio = null;
      }
    });
  }

  onDestroy(stopAudio);

  async function refresh() {
    loading = true;
    loadError = null;
    try {
      const [voiceRes, genRes] = await Promise.all([
        fetchVoiceVoices(),
        fetchVoiceGenerations(),
      ]);
      voices = voiceRes.voices;
      generations = genRes.generations;
      if (!voiceRes.available || !genRes.available) {
        loadError =
          voiceRes.error ||
          genRes.error ||
          "声工房（irodori-server）と通信できませんでした";
      }
      if (!initialized) {
        initialized = true;
        lineText = initialText;
        if (voices.length > 0) {
          const preferred =
            initialVoiceId !== undefined
              ? voices.find((v) => v.id === initialVoiceId)
              : undefined;
          selectedVoiceId = (preferred ?? voices[0]).id;
        } else if (generations.length > 0) {
          tab = "history";
        }
      } else if (
        selectedVoiceId === null ||
        !voices.some((v) => v.id === selectedVoiceId)
      ) {
        selectedVoiceId = voices[0]?.id ?? null;
      }
    } catch {
      loadError = "声工房（irodori-server）から一覧を取得できませんでした";
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void refresh();
  });

  function switchTab(next: Tab) {
    stopAudio();
    tab = next;
  }

  async function synthesize() {
    if (generating || selectedVoiceId === null) {
      return;
    }
    const text = lineText.trim();
    if (!text) {
      generateError = "セリフを入力してください";
      return;
    }
    stopAudio();
    generating = true;
    generateError = null;
    try {
      const result = await synthesizeVoiceSpeech({
        voice_id: selectedVoiceId,
        text,
        speed,
      });
      generated = result;
      void fetchVoiceGenerations()
        .then((res) => {
          if (res.available) {
            generations = res.generations;
          }
        })
        .catch(() => undefined);
    } catch (error) {
      generateError =
        error instanceof Refused
          ? error.message
          : "音声を生成できませんでした。もう一度試してください";
    } finally {
      generating = false;
    }
  }

  function adoptGenerated() {
    if (!generated) {
      return;
    }
    stopAudio();
    const speaker = voices.find((v) => v.id === generated!.voice_id)?.name;
    onpick({
      ref: `voice_gen:${generated.generation_id}`,
      audioUrl: generated.audio_url,
      label: speaker
        ? `${speaker}（#${generated.generation_id}）`
        : `音声 #${generated.generation_id}`,
      durationSecs: generated.duration_secs ?? undefined,
      text: generated.text,
      character: speaker,
      voiceId: generated.voice_id,
    });
  }

  function adoptHistory(gen: VoiceGeneration) {
    stopAudio();
    const speaker = voiceDisplayName(gen, voices);
    onpick({
      ref: `voice_gen:${gen.id}`,
      audioUrl: voiceGenerationAudioUrl(gen.id),
      label: `${speaker}（#${gen.id}）`,
      text: gen.text || undefined,
      character:
        gen.character?.trim() ||
        voices.find((v) => v.id === gen.voice_id)?.name ||
        undefined,
      voiceId: gen.voice_id ?? undefined,
    });
  }

  function onLineKeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void synthesize();
    }
  }
</script>

<Modal title="声工房から選ぶ" wide {onclose}>
  <div class="voice-wrap">
    <div class="voice-bar">
      <div class="tabs" role="tablist" aria-label="声工房のモード">
        <button
          class="tab-btn"
          type="button"
          role="tab"
          aria-selected={tab === "create"}
          onclick={() => switchTab("create")}
        >
          <Icon name="mic" />
          <span>声を作る</span>
        </button>
        <button
          class="tab-btn"
          type="button"
          role="tab"
          aria-selected={tab === "history"}
          onclick={() => switchTab("history")}
        >
          <span>履歴から選ぶ</span>
          <span class="tab-count">{generations.length}</span>
        </button>
      </div>
      <button
        class="icon-btn"
        type="button"
        aria-label="声工房を再読み込み"
        title="再読み込み"
        disabled={loading || generating}
        onclick={() => void refresh()}
      >
        <Icon name="refresh-cw" />
      </button>
    </div>

    {#if loadError}
      <div class="error-row" role="alert">
        <p class="problem">{loadError}</p>
        <button
          class="btn small"
          type="button"
          disabled={loading}
          onclick={() => void refresh()}
        >
          再試行
        </button>
      </div>
    {/if}

    {#if loading && !initialized}
      <p class="voice-state">
        <span class="spinner" aria-hidden="true"></span>
        <span>声工房を読み込んでいます…</span>
      </p>
    {:else if tab === "create"}
      <div class="create-pane" role="tabpanel">
        {#if voices.length === 0}
          <div class="voice-empty">
            <p>
              声工房に登録済みの話者がまだありません。irodori-server
              側でキャラクターの声を登録すると、ここから直接セリフを作れます。
            </p>
            {#if generations.length > 0}
              <button
                class="btn small"
                type="button"
                onclick={() => switchTab("history")}
              >
                履歴から選ぶ（{generations.length} 件）
              </button>
            {/if}
          </div>
        {:else}
          <div class="speaker-section">
            <span class="field-label">話者</span>
            <div class="speaker-chips" role="radiogroup" aria-label="話者">
              {#each voices as voice (voice.id)}
                <button
                  class="chip"
                  class:active={selectedVoiceId === voice.id}
                  type="button"
                  role="radio"
                  aria-checked={selectedVoiceId === voice.id}
                  disabled={generating}
                  onclick={() => {
                    selectedVoiceId = voice.id;
                    generateError = null;
                  }}
                >
                  <span>{voice.name}</span>
                </button>
              {/each}
            </div>
            {#if selectedVoice}
              {@const sampleUrl = voiceSampleAudioUrl(selectedVoice.id)}
              <div class="speaker-meta">
                <button
                  class="btn small sample-btn"
                  type="button"
                  onclick={() => togglePlay(sampleUrl)}
                >
                  <Icon name={playingUrl === sampleUrl ? "square" : "play"} />
                  <span
                    >{playingUrl === sampleUrl ? "停止" : "サンプル試聴"}</span
                  >
                </button>
                {#if selectedVoice.caption}
                  <span class="speaker-caption">{selectedVoice.caption}</span>
                {/if}
              </div>
            {/if}
          </div>

          <label class="line-field">
            <span class="field-label">セリフ</span>
            <textarea
              rows="3"
              bind:value={lineText}
              disabled={generating}
              placeholder="キャラクターに話させるセリフを入力（Ctrl+Enter で生成）"
              data-autofocus
              onkeydown={onLineKeydown}></textarea>
          </label>

          <div class="synth-bar">
            <div class="speed-group" role="group" aria-label="読み上げ速度">
              <span class="field-label">速さ</span>
              {#each SPEED_PRESETS as preset (preset)}
                <button
                  class="chip"
                  class:active={speed === preset}
                  type="button"
                  aria-pressed={speed === preset}
                  disabled={generating}
                  onclick={() => (speed = preset)}
                >
                  {preset === 1 ? "1.0" : Number(preset.toFixed(2))}x
                </button>
              {/each}
            </div>
            <button
              class="btn primary synth-btn"
              type="button"
              disabled={generating ||
                selectedVoiceId === null ||
                lineText.trim() === ""}
              onclick={() => void synthesize()}
            >
              {#if generating}
                <span class="spinner" aria-hidden="true"></span>
                <span>生成中…</span>
              {:else}
                <Icon name="mic" />
                <span>声を生成</span>
              {/if}
            </button>
          </div>

          {#if generateError}
            <p class="problem" role="alert">{generateError}</p>
          {/if}

          {#if generated}
            <div class="result-card" role="region" aria-label="生成した音声">
              <div class="result-head">
                <span class="result-title">
                  生成結果 #{generated.generation_id}
                  {#if formatDurationSecs(generated.duration_secs)}
                    ・{formatDurationSecs(generated.duration_secs)}
                  {/if}
                </span>
                {#if generated.seed}
                  <span class="badge">seed {generated.seed}</span>
                {/if}
              </div>
              <!-- svelte-ignore a11y_media_has_caption -->
              <audio controls src={generated.audio_url}></audio>
              <div class="result-actions">
                <button
                  class="btn small"
                  type="button"
                  disabled={generating}
                  onclick={() => void synthesize()}
                >
                  <Icon name="refresh-cw" />
                  <span>作り直す</span>
                </button>
                <button
                  class="btn primary small"
                  type="button"
                  disabled={generating}
                  onclick={adoptGenerated}
                >
                  <Icon name="check" />
                  <span>この音声を使う</span>
                </button>
              </div>
            </div>
          {/if}
        {/if}
      </div>
    {:else}
      <div class="history-pane" role="tabpanel">
        <div class="history-filters">
          <button
            class="chip"
            class:active={favoriteOnly}
            type="button"
            aria-pressed={favoriteOnly}
            onclick={() => (favoriteOnly = !favoriteOnly)}
          >
            <Icon name={favoriteOnly ? "star-filled" : "star"} />
            <span>お気に入り</span>
          </button>
          {#if voices.length > 0}
            <button
              class="chip"
              class:active={filterVoiceId === null}
              type="button"
              aria-pressed={filterVoiceId === null}
              onclick={() => (filterVoiceId = null)}
            >
              全話者
            </button>
            {#each voices as voice (voice.id)}
              <button
                class="chip"
                class:active={filterVoiceId === voice.id}
                type="button"
                aria-pressed={filterVoiceId === voice.id}
                onclick={() =>
                  (filterVoiceId =
                    filterVoiceId === voice.id ? null : voice.id)}
              >
                {voice.name}
              </button>
            {/each}
          {/if}
        </div>

        {#if filteredGenerations.length === 0}
          <div class="voice-empty">
            <p>
              {generations.length === 0
                ? "声工房に生成履歴がまだありません。"
                : "条件に合う音声履歴がありません。"}
            </p>
          </div>
        {:else}
          <ul class="history-list">
            {#each filteredGenerations as gen (gen.id)}
              {@const url = voiceGenerationAudioUrl(gen.id)}
              {@const speaker = voiceDisplayName(gen, voices)}
              <li class="history-row">
                <button
                  class="icon-btn play-btn"
                  type="button"
                  aria-label={playingUrl === url
                    ? `音声 #${gen.id} を停止`
                    : `音声 #${gen.id} を再生`}
                  title={playingUrl === url ? "停止" : "試聴"}
                  onclick={() => togglePlay(url)}
                >
                  <Icon name={playingUrl === url ? "square" : "play"} />
                </button>
                <div class="row-main">
                  <div class="row-head">
                    <span class="badge speaker">{speaker}</span>
                    {#if gen.favorite}
                      <span class="fav-mark" aria-label="お気に入り">
                        <Icon name="star-filled" />
                      </span>
                    {/if}
                    {#if gen.speed !== 1}
                      <span class="badge">{gen.speed}x</span>
                    {/if}
                    <span class="row-id">#{gen.id}</span>
                  </div>
                  <p class="row-text">{gen.text || "（テキストなし）"}</p>
                </div>
                <button
                  class="btn primary small"
                  type="button"
                  onclick={() => adoptHistory(gen)}
                >
                  使う
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </div>
</Modal>

<style lang="sass">
  .voice-wrap
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .voice-bar
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .tabs
    display: flex
    align-items: center
    gap: var(--sp-1)

  .tab-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-1) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 500
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &[aria-selected="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-on-surface)

  .tab-count
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    color: var(--c-muted)

  .voice-state
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: var(--sp-3) 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .error-row
    display: flex
    align-items: center
    gap: var(--sp-2)

    .problem
      flex: 1 1 0

  .problem
    margin: 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .voice-empty
    display: flex
    flex-direction: column
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-4)
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-md)
    text-align: center

    p
      margin: 0
      color: var(--c-muted)
      font-size: var(--fs-sm)

  .create-pane, .history-pane
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .field-label
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 600

  .speaker-section
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .speaker-chips, .speed-group, .history-filters
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1)

  .chip
    display: inline-flex
    align-items: center
    gap: 4px
    padding: 3px var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    cursor: pointer

    &:hover:not(:disabled)
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    &.active
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-on-surface)

    &:disabled
      opacity: 0.5
      cursor: default

  .speaker-meta
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .speaker-caption
    font-size: var(--fs-xs)
    color: var(--c-muted)

  .line-field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

    textarea
      width: 100%
      padding: var(--sp-2) var(--sp-3)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-md)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-md)
      line-height: 1.5
      resize: vertical

      &::placeholder
        color: var(--c-muted)

  .synth-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .synth-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)

  .btn.small
    display: inline-flex
    align-items: center
    gap: 4px
    padding: 4px 10px
    font-size: var(--fs-xs)
    white-space: nowrap

  .btn.primary
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-on-accent)
    font-weight: 600

    &:hover:not(:disabled)
      background: var(--c-accent)
      filter: brightness(1.08)

    &:disabled
      opacity: 0.5
      cursor: default

  .result-card
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-md)
    background: var(--c-surface)

    audio
      width: 100%
      height: 36px

  .result-head
    display: flex
    align-items: center
    gap: var(--sp-2)

  .result-title
    font-size: var(--fs-sm)
    font-weight: 600
    color: var(--c-on-surface)
    font-variant-numeric: tabular-nums

  .result-actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)

  .history-list
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none
    max-height: 48dvh
    overflow-y: auto

  .history-row
    display: flex
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)

  .play-btn
    flex-shrink: 0

  .row-main
    flex: 1 1 0
    min-width: 0
    display: flex
    flex-direction: column
    gap: 2px

  .row-head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1)
    font-variant-numeric: tabular-nums

  .badge
    padding: 1px 6px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    font-size: var(--fs-xs)

    &.speaker
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-on-surface)
      font-weight: 500

  .fav-mark
    display: inline-flex
    color: var(--c-accent)

  .row-id
    font-size: var(--fs-xs)
    color: var(--c-muted)

  .row-text
    margin: 0
    font-size: var(--fs-sm)
    color: var(--c-on-surface)
    overflow: hidden
    text-overflow: ellipsis
    display: -webkit-box
    -webkit-line-clamp: 2
    -webkit-box-orient: vertical
</style>
