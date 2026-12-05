<script lang="ts">
  import { untrack } from "svelte";
  import {
    Refused,
    assetThumbUrl,
    catalogVideoThumbUrl,
    catalogVideoUrl,
    deleteCatalogVideo,
    fetchAssets,
    fetchCatalogVideos,
    patchAsset,
    patchCatalogVideo,
    updateRefmod,
    uploadCatalogVideo,
    type Asset,
    type CatalogVideo,
    type CatalogVideoRole,
    type RefmodChangeResult,
    type RefmodItem,
  } from "./api";
  import {
    CATALOG_CATEGORIES,
    VIDEO_ROLES,
    avoidModelHits,
    categoryLabel,
    collectTags,
    filterAssets,
    filterRefmods,
    filterVideos,
    formatDurationMs,
    formatTagsInput,
    parseTagsInput,
    roleLabel,
    type CatalogTab,
  } from "./catalog";
  import Icon from "./Icon.svelte";
  import { stepTab } from "./labels";
  import Modal from "./Modal.svelte";

  let {
    initialTab = "videos",
    initialRole = "",
    controlnet = false,
    ffmpeg = true,
    selectedModels = [],
    activeRefmods = [],
    refmods = [],
    refmodsAvailable = false,
    onpickrefvideo,
    onpickcontrolvideo,
    onpickasset,
    ontogglerefmod,
    oncreaterefmod,
    oneditrefmod,
    onrefmodupdated,
    onclose,
  }: {
    initialTab?: CatalogTab;
    initialRole?: CatalogVideoRole | "";
    controlnet?: boolean;
    ffmpeg?: boolean;
    selectedModels?: readonly string[];
    activeRefmods?: readonly string[];
    refmods?: RefmodItem[];
    refmodsAvailable?: boolean;
    onpickrefvideo: (video: CatalogVideo) => void;
    onpickcontrolvideo?: (video: CatalogVideo) => void;
    onpickasset: (asset: Asset) => void;
    ontogglerefmod?: (name: string) => void;
    oncreaterefmod?: () => void;
    oneditrefmod?: (name: string) => void;
    onrefmodupdated?: (result: RefmodChangeResult) => void;
    onclose: () => void;
  } = $props();

  const TABS: { id: CatalogTab; label: string; icon: string }[] = [
    { id: "videos", label: "参照動画", icon: "film" },
    { id: "assets", label: "設定画", icon: "image" },
    { id: "refmods", label: "RefMod", icon: "layers" },
  ];

  let tab = $state<CatalogTab>(untrack(() => initialTab));
  let tabButtons = $state<HTMLButtonElement[]>([]);

  let query = $state("");
  let category = $state("");
  let roleFilter = $state<CatalogVideoRole | "">(untrack(() => initialRole));
  let selectedTag = $state("");

  let videos = $state<CatalogVideo[] | null>(null);
  let assets = $state<Asset[] | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);

  // Add video form (progressive disclosure)
  let addingVideo = $state(false);
  let addFile = $state<File | null>(null);
  let addUrl = $state("");
  let addName = $state("");
  let addRole = $state<CatalogVideoRole>("reference");
  let addCategory = $state("motion");
  let addTags = $state("");
  let addNote = $state("");
  let addStrength = $state("");
  let addAvoidModels = $state("");
  let submitting = $state(false);
  let dragOver = $state(false);
  let fileInputEl = $state<HTMLInputElement | undefined>();

  // Inline metadata edit state (one item at a time)
  let editingId = $state<string | null>(null);
  let editName = $state("");
  let editRole = $state<CatalogVideoRole>("reference");
  let editCategory = $state("");
  let editTags = $state("");
  let editNote = $state("");
  let editStrength = $state("");
  let editAvoidModels = $state("");
  let savingEdit = $state(false);
  let deletingId = $state<string | null>(null);

  async function loadVideos() {
    loading = true;
    error = null;
    try {
      videos = await fetchCatalogVideos();
    } catch (err) {
      error =
        err instanceof Refused
          ? err.message
          : "参照動画カタログを読み込めませんでした";
    } finally {
      loading = false;
    }
  }

  async function loadAssets() {
    loading = true;
    error = null;
    try {
      assets = await fetchAssets();
    } catch (err) {
      error =
        err instanceof Refused
          ? err.message
          : "設定画ライブラリを読み込めませんでした";
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (tab === "videos" && videos === null) {
      void loadVideos();
    } else if (tab === "assets" && assets === null) {
      void loadAssets();
    }
  });

  const shownVideos = $derived(
    filterVideos(videos ?? [], {
      role: roleFilter,
      category,
      tag: selectedTag,
      query,
    }),
  );

  const shownAssets = $derived(
    filterAssets(assets ?? [], { category, tag: selectedTag, query }),
  );

  const shownRefmods = $derived(
    filterRefmods(refmods, { category, tag: selectedTag, query }),
  );

  const currentTags = $derived.by(() => {
    if (tab === "videos") return collectTags(videos ?? []);
    if (tab === "assets") return collectTags(assets ?? []);
    return collectTags(refmods);
  });

  function switchTab(next: CatalogTab) {
    tab = next;
    selectedTag = "";
    editingId = null;
    error = null;
    notice = null;
  }

  function onTabKey(event: KeyboardEvent, index: number) {
    const next = stepTab(TABS.length, index, event.key);
    if (next === null) return;
    event.preventDefault();
    switchTab(TABS[next].id);
    tabButtons[next]?.focus();
  }

  function resetAddForm() {
    addFile = null;
    addUrl = "";
    addName = "";
    addRole = "reference";
    addCategory = "motion";
    addTags = "";
    addNote = "";
    addStrength = "";
    addAvoidModels = "";
    addingVideo = false;
  }

  async function submitAddVideo(event: SubmitEvent) {
    event.preventDefault();
    if (submitting) return;
    if (!addFile && !addUrl.trim()) {
      error = "動画ファイルか URL を指定してください";
      return;
    }
    let parsedStrength: number | null = null;
    if (addStrength.trim() !== "") {
      const n = Number(addStrength.trim());
      if (!Number.isFinite(n) || n < 0 || n > 2) {
        error = "推奨強度は 0.0〜2.0 の数値で指定してください";
        return;
      }
      parsedStrength = n;
    }
    submitting = true;
    error = null;
    notice = null;
    try {
      const added = await uploadCatalogVideo({
        file: addFile ?? undefined,
        url: addFile ? undefined : addUrl.trim(),
        name: addName.trim() || undefined,
        role: addRole,
        category: addCategory,
        tags: parseTagsInput(addTags),
        note: addNote.trim(),
        recommendedStrength: parsedStrength,
        avoidModels: parseTagsInput(addAvoidModels),
      });
      const current = videos ?? [];
      videos = [added, ...current.filter((v) => v.id !== added.id)];
      notice = `「${added.name}」を 24fps カタログに登録しました`;
      resetAddForm();
    } catch (err) {
      error =
        err instanceof Refused ? err.message : "参照動画を登録できませんでした";
    } finally {
      submitting = false;
    }
  }

  function startEditVideo(video: CatalogVideo) {
    editingId = video.id;
    editName = video.name;
    editRole = video.role;
    editCategory = video.category ?? "";
    editTags = formatTagsInput(video.tags);
    editNote = video.note ?? "";
    editStrength =
      video.recommended_strength != null
        ? String(video.recommended_strength)
        : "";
    editAvoidModels = formatTagsInput(video.avoid_models);
    error = null;
  }

  async function saveEditVideo(id: string) {
    if (savingEdit) return;
    let parsedStrength: number | null = null;
    if (editStrength.trim() !== "") {
      const n = Number(editStrength.trim());
      if (!Number.isFinite(n) || n < 0 || n > 2) {
        error = "推奨強度は 0.0〜2.0 の数値で指定してください";
        return;
      }
      parsedStrength = n;
    }
    savingEdit = true;
    error = null;
    try {
      const updated = await patchCatalogVideo(id, {
        name: editName.trim() || undefined,
        role: editRole,
        category: editCategory,
        tags: parseTagsInput(editTags),
        note: editNote.trim(),
        recommended_strength: parsedStrength,
        avoid_models: parseTagsInput(editAvoidModels),
      });
      videos = (videos ?? []).map((v) => (v.id === id ? updated : v));
      editingId = null;
      notice = `「${updated.name}」を更新しました`;
    } catch (err) {
      error = err instanceof Refused ? err.message : "更新できませんでした";
    } finally {
      savingEdit = false;
    }
  }

  async function removeVideo(video: CatalogVideo) {
    if (deletingId) return;
    deletingId = video.id;
    error = null;
    try {
      await deleteCatalogVideo(video.id);
      videos = (videos ?? []).filter((v) => v.id !== video.id);
      if (editingId === video.id) editingId = null;
      notice = `「${video.name}」を削除しました`;
    } catch (err) {
      error = err instanceof Refused ? err.message : "削除できませんでした";
    } finally {
      deletingId = null;
    }
  }

  function startEditAsset(asset: Asset) {
    editingId = asset.id;
    editName = asset.name;
    editCategory = asset.category ?? "";
    editTags = formatTagsInput(asset.tags);
    editNote = asset.note ?? "";
    error = null;
  }

  async function saveEditAsset(id: string) {
    if (savingEdit) return;
    savingEdit = true;
    error = null;
    try {
      const updated = await patchAsset(id, {
        name: editName.trim() || undefined,
        category: editCategory,
        tags: parseTagsInput(editTags),
        note: editNote.trim(),
      });
      assets = (assets ?? []).map((a) => (a.id === id ? updated : a));
      editingId = null;
      notice = `「${updated.name}」のタグを更新しました`;
    } catch (err) {
      error = err instanceof Refused ? err.message : "更新できませんでした";
    } finally {
      savingEdit = false;
    }
  }

  function startEditRefmodMeta(item: RefmodItem) {
    editingId = item.name;
    editCategory = item.category ?? "";
    editTags = formatTagsInput(item.tags);
    error = null;
  }

  async function saveEditRefmodMeta(name: string) {
    if (savingEdit) return;
    savingEdit = true;
    error = null;
    try {
      const res = await updateRefmod(name, {
        category: editCategory,
        tags: parseTagsInput(editTags),
      });
      onrefmodupdated?.(res);
      editingId = null;
      notice = `「${name}」のタグを更新しました`;
    } catch (err) {
      error = err instanceof Refused ? err.message : "更新できませんでした";
    } finally {
      savingEdit = false;
    }
  }

  function handleDrop(event: DragEvent) {
    event.preventDefault();
    dragOver = false;
    const file = event.dataTransfer?.files?.[0];
    if (file && file.type.startsWith("video/")) {
      addFile = file;
      addUrl = "";
      if (!addName) addName = file.name.replace(/\.[^.]+$/, "");
      addingVideo = true;
    }
  }
</script>

<Modal title="素材カタログ" wide {onclose}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="catalog-wrap"
    class:drag-over={dragOver}
    ondragover={(e) => {
      e.preventDefault();
      if (tab === "videos") dragOver = true;
    }}
    ondragleave={() => {
      dragOver = false;
    }}
    ondrop={handleDrop}
  >
    <div class="catalog-top">
      <div class="catalog-tabs" role="tablist" aria-label="カタログ種別">
        {#each TABS as item, idx (item.id)}
          <button
            bind:this={tabButtons[idx]}
            class="cat-tab"
            class:active={tab === item.id}
            type="button"
            role="tab"
            aria-selected={tab === item.id}
            tabindex={tab === item.id ? 0 : -1}
            onclick={() => switchTab(item.id)}
            onkeydown={(e) => onTabKey(e, idx)}
          >
            <Icon name={item.icon} />
            <span>{item.label}</span>
          </button>
        {/each}
      </div>

      {#if tab === "videos"}
        <button
          class="btn primary small"
          type="button"
          disabled={!ffmpeg}
          title={ffmpeg
            ? "動画ファイルまたは URL を 24fps 化して登録"
            : "ffmpeg が見つからないため動画登録できません"}
          onclick={() => {
            addingVideo = !addingVideo;
            error = null;
          }}
        >
          <Icon name={addingVideo ? "x" : "plus"} />
          <span>{addingVideo ? "閉じる" : "動画を追加"}</span>
        </button>
      {:else if tab === "refmods" && refmodsAvailable && oncreaterefmod}
        <button
          class="btn primary small"
          type="button"
          onclick={oncreaterefmod}
        >
          <Icon name="plus" />
          <span>新規 RefMod</span>
        </button>
      {/if}
    </div>

    <div class="catalog-filters">
      <label class="filter-search">
        <span class="sr-only">検索</span>
        <Icon name="search" />
        <input
          type="search"
          placeholder="名前・タグ・メモで絞り込み"
          bind:value={query}
        />
      </label>

      <label class="filter-select">
        <span class="filter-label">カテゴリ</span>
        <select bind:value={category}>
          {#each CATALOG_CATEGORIES as opt (opt.id)}
            <option value={opt.id}>{opt.label}</option>
          {/each}
        </select>
      </label>

      {#if tab === "videos"}
        <label class="filter-select">
          <span class="filter-label">種別</span>
          <select bind:value={roleFilter}>
            {#each VIDEO_ROLES as opt (opt.id)}
              <option value={opt.id}>{opt.label}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>

    {#if currentTags.length > 0}
      <div class="tag-strip" role="group" aria-label="タグ絞り込み">
        {#each currentTags.slice(0, 20) as item (item.tag)}
          <button
            class="tag-chip"
            class:active={selectedTag === item.tag}
            type="button"
            aria-pressed={selectedTag === item.tag}
            onclick={() => {
              selectedTag = selectedTag === item.tag ? "" : item.tag;
            }}
          >
            <span>#{item.tag}</span>
            <span class="num">{item.count}</span>
          </button>
        {/each}
      </div>
    {/if}

    {#if notice}
      <p class="cat-notice" role="status">{notice}</p>
    {/if}
    {#if error}
      <p class="problem" role="alert">{error}</p>
    {/if}

    {#if tab === "videos" && addingVideo}
      <form class="add-panel" onsubmit={submitAddVideo}>
        <div class="add-grid">
          <div class="field-group span-2">
            <label for="cat-add-url">動画ファイル（D&amp;D可）または URL</label>
            <div class="source-row">
              {#if addFile}
                <span class="file-pill">
                  <span class="file-pill-name">{addFile.name}</span>
                  <button
                    class="icon-btn mini"
                    type="button"
                    aria-label="選択ファイルを外す"
                    onclick={() => {
                      addFile = null;
                    }}
                  >
                    <Icon name="x" />
                  </button>
                </span>
              {:else}
                <input
                  id="cat-add-url"
                  type="url"
                  placeholder="https://... または depot の動画 URL"
                  bind:value={addUrl}
                />
              {/if}
              <input
                bind:this={fileInputEl}
                type="file"
                accept="video/*"
                hidden
                onchange={(e) => {
                  const picked = (e.currentTarget as HTMLInputElement)
                    .files?.[0];
                  if (picked) {
                    addFile = picked;
                    addUrl = "";
                    if (!addName) {
                      addName = picked.name.replace(/\.[^.]+$/, "");
                    }
                  }
                }}
              />
              <button
                class="btn small"
                type="button"
                onclick={() => fileInputEl?.click()}
              >
                ファイルを選ぶ
              </button>
            </div>
          </div>

          <div class="field-group">
            <label for="cat-add-name">表示名</label>
            <input
              id="cat-add-name"
              type="text"
              placeholder="例: 360度ターン（省略時はファイル名）"
              bind:value={addName}
            />
          </div>

          <div class="field-group">
            <label for="cat-add-role">種別</label>
            <select id="cat-add-role" bind:value={addRole}>
              <option value="reference"
                >参照動画 (&lt;Video&gt;・最大15秒)</option
              >
              <option value="depth">Depth (ControlNet 用)</option>
              <option value="pose">DWPose (ControlNet 用)</option>
            </select>
          </div>

          <div class="field-group">
            <label for="cat-add-cat">カテゴリ</label>
            <select id="cat-add-cat" bind:value={addCategory}>
              {#each CATALOG_CATEGORIES.filter((c) => c.id !== "") as opt (opt.id)}
                <option value={opt.id}>{opt.label}</option>
              {/each}
            </select>
          </div>

          <div class="field-group">
            <label for="cat-add-tags">タグ（カンマ区切り）</label>
            <input
              id="cat-add-tags"
              type="text"
              placeholder="例: ターン, 全身, 正面"
              bind:value={addTags}
            />
          </div>

          <div class="field-group">
            <label for="cat-add-note">メモ（画角・使い方など）</label>
            <input
              id="cat-add-note"
              type="text"
              placeholder="例: 全身画角推奨"
              bind:value={addNote}
            />
          </div>

          {#if addRole !== "reference"}
            <div class="field-group">
              <label for="cat-add-str">推奨強度（ControlNet 0.0〜2.0）</label>
              <input
                id="cat-add-str"
                type="text"
                inputmode="decimal"
                placeholder="例: 0.9"
                bind:value={addStrength}
              />
            </div>

            <div class="field-group span-2">
              <label for="cat-add-avoid">非推奨モデル（カンマ区切り）</label>
              <input
                id="cat-add-avoid"
                type="text"
                placeholder="例: Singularity V2"
                bind:value={addAvoidModels}
              />
            </div>
          {/if}
        </div>

        <div class="add-actions">
          <button
            class="btn small"
            type="button"
            disabled={submitting}
            onclick={resetAddForm}
          >
            キャンセル
          </button>
          <button class="btn primary small" type="submit" disabled={submitting}>
            {submitting ? "24fps 変換して登録中…" : "登録する"}
          </button>
        </div>
      </form>
    {/if}

    <div class="catalog-body" role="tabpanel">
      {#if tab === "videos"}
        {#if loading && videos === null}
          <p class="cat-empty">読み込み中…</p>
        {:else if shownVideos.length === 0}
          <div class="cat-empty">
            <p>
              {(videos?.length ?? 0) === 0
                ? "まだ参照動画が登録されていません。「動画を追加」またはドラッグ＆ドロップで 24fps 素材を登録できます。"
                : "条件に合う参照動画がありません。"}
            </p>
          </div>
        {:else}
          <div class="video-grid">
            {#each shownVideos as video (video.id)}
              {@const avoidHits = avoidModelHits(video, selectedModels)}
              {@const editing = editingId === video.id}
              <article class="cat-card">
                <a
                  class="card-media"
                  href={catalogVideoUrl(video.id)}
                  target="_blank"
                  rel="noreferrer"
                  title={`${video.name} を新しいタブで再生`}
                >
                  <img
                    src={catalogVideoThumbUrl(video.id)}
                    alt={video.name}
                    loading="lazy"
                  />
                  <span class="role-badge" data-role={video.role}>
                    {roleLabel(video.role)}
                  </span>
                  <span class="dur-badge num">
                    {formatDurationMs(video.duration_ms)}
                  </span>
                </a>

                <div class="card-info">
                  <div class="card-head">
                    <h3 class="card-title" title={video.name}>{video.name}</h3>
                    <div class="card-icon-actions">
                      <button
                        class="icon-btn mini"
                        type="button"
                        aria-label={`${video.name} を編集`}
                        title="メタデータ編集"
                        onclick={() =>
                          editing ? (editingId = null) : startEditVideo(video)}
                      >
                        <Icon name="pencil" />
                      </button>
                      <button
                        class="icon-btn mini danger"
                        type="button"
                        aria-label={`${video.name} を削除`}
                        title="削除"
                        disabled={deletingId === video.id}
                        onclick={() => void removeVideo(video)}
                      >
                        <Icon name="trash" />
                      </button>
                    </div>
                  </div>

                  <div class="card-meta num">
                    <span>{video.width}×{video.height}</span>
                    <span>{video.frame_count}f</span>
                    {#if video.category}
                      <span class="meta-pill"
                        >{categoryLabel(video.category)}</span
                      >
                    {/if}
                    {#if video.recommended_strength != null}
                      <span class="meta-pill"
                        >強度 {video.recommended_strength}</span
                      >
                    {/if}
                  </div>

                  {#if (video.tags?.length ?? 0) > 0}
                    <div class="card-tags">
                      {#each video.tags ?? [] as t (t)}
                        <span class="mini-tag">#{t}</span>
                      {/each}
                    </div>
                  {/if}

                  {#if video.note}
                    <p class="card-note">{video.note}</p>
                  {/if}

                  {#if avoidHits.length > 0}
                    <p class="card-warn" role="note">
                      <Icon name="alert-triangle" />
                      <span>{avoidHits.join(" / ")} は非推奨</span>
                    </p>
                  {/if}

                  {#if editing}
                    <div class="inline-edit">
                      <label>
                        <span>名前</span>
                        <input type="text" bind:value={editName} />
                      </label>
                      <label>
                        <span>種別</span>
                        <select bind:value={editRole}>
                          <option value="reference">参照動画</option>
                          <option value="depth">Depth</option>
                          <option value="pose">DWPose</option>
                        </select>
                      </label>
                      <label>
                        <span>カテゴリ</span>
                        <select bind:value={editCategory}>
                          {#each CATALOG_CATEGORIES as opt (opt.id)}
                            <option value={opt.id}>{opt.label}</option>
                          {/each}
                        </select>
                      </label>
                      <label>
                        <span>タグ</span>
                        <input type="text" bind:value={editTags} />
                      </label>
                      <label>
                        <span>メモ</span>
                        <input type="text" bind:value={editNote} />
                      </label>
                      {#if editRole !== "reference"}
                        <label>
                          <span>推奨強度</span>
                          <input
                            type="text"
                            inputmode="decimal"
                            bind:value={editStrength}
                          />
                        </label>
                        <label>
                          <span>非推奨モデル</span>
                          <input type="text" bind:value={editAvoidModels} />
                        </label>
                      {/if}
                      <div class="inline-edit-actions">
                        <button
                          class="btn small"
                          type="button"
                          onclick={() => (editingId = null)}
                        >
                          閉じる
                        </button>
                        <button
                          class="btn primary small"
                          type="button"
                          disabled={savingEdit}
                          onclick={() => void saveEditVideo(video.id)}
                        >
                          保存
                        </button>
                      </div>
                    </div>
                  {:else}
                    <div class="card-apply">
                      {#if video.role === "reference" || !controlnet || !onpickcontrolvideo}
                        <button
                          class="btn small apply-btn"
                          type="button"
                          onclick={() => {
                            onpickrefvideo(video);
                            onclose();
                          }}
                        >
                          参照動画にセット
                        </button>
                      {:else}
                        <button
                          class="btn small apply-btn"
                          type="button"
                          onclick={() => {
                            onpickcontrolvideo(video);
                            onclose();
                          }}
                        >
                          お手本にセット
                        </button>
                      {/if}
                    </div>
                  {/if}
                </div>
              </article>
            {/each}
          </div>
        {/if}
      {:else if tab === "assets"}
        {#if loading && assets === null}
          <p class="cat-empty">読み込み中…</p>
        {:else if shownAssets.length === 0}
          <div class="cat-empty">
            <p>条件に合う設定画がありません。</p>
          </div>
        {:else}
          <div class="asset-grid">
            {#each shownAssets as asset (asset.id)}
              {@const editing = editingId === asset.id}
              <article class="cat-card">
                <div class="card-media square">
                  <img
                    src={assetThumbUrl(asset.id)}
                    alt={asset.name}
                    loading="lazy"
                  />
                </div>
                <div class="card-info">
                  <div class="card-head">
                    <h3 class="card-title" title={asset.name}>{asset.name}</h3>
                    <button
                      class="icon-btn mini"
                      type="button"
                      aria-label={`${asset.name} のタグを編集`}
                      title="タグ・カテゴリ編集"
                      onclick={() =>
                        editing ? (editingId = null) : startEditAsset(asset)}
                    >
                      <Icon name="pencil" />
                    </button>
                  </div>
                  <div class="card-meta num">
                    <span>{asset.width}×{asset.height}</span>
                    {#if asset.category}
                      <span class="meta-pill"
                        >{categoryLabel(asset.category)}</span
                      >
                    {/if}
                  </div>
                  {#if (asset.tags?.length ?? 0) > 0}
                    <div class="card-tags">
                      {#each asset.tags ?? [] as t (t)}
                        <span class="mini-tag">#{t}</span>
                      {/each}
                    </div>
                  {/if}
                  {#if editing}
                    <div class="inline-edit">
                      <label>
                        <span>名前</span>
                        <input type="text" bind:value={editName} />
                      </label>
                      <label>
                        <span>カテゴリ</span>
                        <select bind:value={editCategory}>
                          {#each CATALOG_CATEGORIES as opt (opt.id)}
                            <option value={opt.id}>{opt.label}</option>
                          {/each}
                        </select>
                      </label>
                      <label>
                        <span>タグ</span>
                        <input type="text" bind:value={editTags} />
                      </label>
                      <label>
                        <span>メモ</span>
                        <input type="text" bind:value={editNote} />
                      </label>
                      <div class="inline-edit-actions">
                        <button
                          class="btn small"
                          type="button"
                          onclick={() => (editingId = null)}
                        >
                          閉じる
                        </button>
                        <button
                          class="btn primary small"
                          type="button"
                          disabled={savingEdit}
                          onclick={() => void saveEditAsset(asset.id)}
                        >
                          保存
                        </button>
                      </div>
                    </div>
                  {:else}
                    <div class="card-apply">
                      <button
                        class="btn small apply-btn"
                        type="button"
                        onclick={() => {
                          onpickasset(asset);
                          onclose();
                        }}
                      >
                        設定画に追加
                      </button>
                    </div>
                  {/if}
                </div>
              </article>
            {/each}
          </div>
        {/if}
      {:else if shownRefmods.length === 0}
        <div class="cat-empty">
          <p>
            {refmods.length === 0
              ? "RefMod がありません。"
              : "条件に合う RefMod がありません。"}
          </p>
        </div>
      {:else}
        <ul class="refmod-list">
          {#each shownRefmods as item (item.name)}
            {@const applied = activeRefmods.includes(item.name)}
            {@const editing = editingId === item.name}
            <li class="refmod-row">
              <div class="refmod-thumb">
                {#if item.assets.length > 0}
                  <img
                    src={item.assets[0].thumb}
                    alt={item.name}
                    loading="lazy"
                  />
                {:else}
                  <Icon name="layers" />
                {/if}
              </div>
              <div class="refmod-main">
                <div class="refmod-head">
                  <span class="refmod-name">{item.name}</span>
                  {#if item.category}
                    <span class="meta-pill">{categoryLabel(item.category)}</span
                    >
                  {/if}
                  {#if item.tokens > 0}
                    <span class="meta-pill num"
                      >{item.tokens.toLocaleString()} tok</span
                    >
                  {/if}
                </div>
                <p class="card-note">{item.description || "外見要約未設定"}</p>
                {#if (item.tags?.length ?? 0) > 0}
                  <div class="card-tags">
                    {#each item.tags ?? [] as t (t)}
                      <span class="mini-tag">#{t}</span>
                    {/each}
                  </div>
                {/if}
                {#if editing}
                  <div class="inline-edit compact">
                    <label>
                      <span>カテゴリ</span>
                      <select bind:value={editCategory}>
                        {#each CATALOG_CATEGORIES as opt (opt.id)}
                          <option value={opt.id}>{opt.label}</option>
                        {/each}
                      </select>
                    </label>
                    <label>
                      <span>タグ</span>
                      <input type="text" bind:value={editTags} />
                    </label>
                    <div class="inline-edit-actions">
                      <button
                        class="btn small"
                        type="button"
                        onclick={() => (editingId = null)}
                      >
                        閉じる
                      </button>
                      <button
                        class="btn primary small"
                        type="button"
                        disabled={savingEdit}
                        onclick={() => void saveEditRefmodMeta(item.name)}
                      >
                        保存
                      </button>
                    </div>
                  </div>
                {/if}
              </div>
              <div class="refmod-actions">
                {#if ontogglerefmod}
                  <button
                    class="btn small"
                    class:applied
                    type="button"
                    aria-pressed={applied}
                    onclick={() => ontogglerefmod(item.name)}
                  >
                    {#if applied}
                      <Icon name="check" />
                      <span>適用中</span>
                    {:else}
                      <span>適用</span>
                    {/if}
                  </button>
                {/if}
                <button
                  class="icon-btn mini"
                  type="button"
                  aria-label={`${item.name} のタグを編集`}
                  title="タグ・カテゴリ編集"
                  onclick={() =>
                    editing ? (editingId = null) : startEditRefmodMeta(item)}
                >
                  <Icon name="tag" />
                </button>
                {#if oneditrefmod}
                  <button
                    class="icon-btn mini"
                    type="button"
                    aria-label={`${item.name} を RefMod スタジオで編集`}
                    title="RefMod 編集"
                    onclick={() => {
                      onclose();
                      oneditrefmod(item.name);
                    }}
                  >
                    <Icon name="pencil" />
                  </button>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
</Modal>

<style lang="sass">
  .catalog-wrap
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-height: 360px
    border-radius: var(--radius-md)

    &.drag-over
      outline: 2px dashed var(--c-accent)
      outline-offset: 4px

  .catalog-top
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    flex-wrap: wrap

  .catalog-tabs
    display: inline-flex
    gap: var(--sp-1)
    padding: 3px
    background: var(--c-wash-base)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)

  .cat-tab
    display: inline-flex
    align-items: center
    gap: 6px
    min-height: 34px
    padding: 4px 12px
    border: 1px solid transparent
    border-radius: var(--radius-sm)
    background: transparent
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 500
    cursor: pointer

    &:hover
      color: var(--c-on-surface)
      background: var(--c-hover-1)

    &.active
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      border-color: var(--c-border)

  .catalog-filters
    display: flex
    align-items: center
    gap: var(--sp-2)
    flex-wrap: wrap

  .filter-search
    display: flex
    align-items: center
    gap: 6px
    flex: 1 1 220px
    min-height: 36px
    padding: 0 10px
    background: var(--c-input)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    color: var(--c-muted)

    input
      flex: 1
      min-width: 0
      border: none
      background: transparent
      color: var(--c-on-surface)
      font-size: var(--fs-sm)
      outline: none

  .filter-select
    display: inline-flex
    align-items: center
    gap: 6px
    font-size: var(--fs-xs)
    color: var(--c-muted)

    select
      min-height: 36px
      padding: 4px 8px
      background: var(--c-input)
      color: var(--c-on-surface)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      font-size: var(--fs-sm)

  .tag-strip
    display: flex
    flex-wrap: wrap
    gap: 6px

  .tag-chip
    display: inline-flex
    align-items: center
    gap: 4px
    padding: 3px 10px
    border-radius: var(--radius-full)
    border: 1px solid var(--c-border)
    background: var(--c-surface)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    cursor: pointer

    &:hover
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    &.active
      background: var(--c-accent-subtle)
      border-color: var(--c-accent)
      color: var(--c-accent-ink)

  .cat-notice
    margin: 0
    padding: var(--sp-2) var(--sp-3)
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-size: var(--fs-sm)

  .add-panel
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    padding: var(--sp-3)
    background: var(--c-surface)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)

  .add-grid
    display: grid
    grid-template-columns: repeat(2, minmax(0, 1fr))
    gap: var(--sp-2) var(--sp-3)

    @media (max-width: 680px)
      grid-template-columns: 1fr

  .field-group
    display: flex
    flex-direction: column
    gap: 4px

    &.span-2
      grid-column: 1 / -1

    label
      font-size: var(--fs-xs)
      font-weight: 500
      color: var(--c-muted)

    input, select
      min-height: 34px
      padding: 6px 8px
      background: var(--c-input)
      color: var(--c-on-surface)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      font-size: var(--fs-sm)

  .source-row
    display: flex
    gap: var(--sp-2)
    align-items: center

    input
      flex: 1
      min-width: 0

  .file-pill
    display: inline-flex
    align-items: center
    gap: 6px
    flex: 1
    min-width: 0
    padding: 4px 8px
    background: var(--c-accent-subtle)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    font-size: var(--fs-sm)

  .file-pill-name
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  .add-actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)

  .catalog-body
    min-height: 220px
    max-height: 58vh
    overflow-y: auto
    padding-right: 2px

  .cat-empty
    padding: var(--sp-5)
    text-align: center
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .video-grid
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr))
    gap: var(--sp-3)

  .asset-grid
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr))
    gap: var(--sp-3)

  .cat-card
    display: flex
    flex-direction: column
    background: var(--c-surface-raised)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    overflow: hidden

  .card-media
    position: relative
    display: block
    aspect-ratio: 16 / 9
    background: var(--c-surface)
    overflow: hidden

    &.square
      aspect-ratio: 1 / 1

    img
      width: 100%
      height: 100%
      object-fit: cover
      display: block

  .role-badge, .dur-badge
    position: absolute
    bottom: 6px
    padding: 2px 7px
    border-radius: var(--radius-full)
    border: 1px solid var(--c-border)
    font-size: var(--fs-xs)
    font-weight: 600
    background: var(--c-surface-raised)
    color: var(--c-on-surface)

  .role-badge
    left: 6px

  .dur-badge
    right: 6px

  .card-info
    display: flex
    flex-direction: column
    gap: 6px
    padding: var(--sp-2) var(--sp-3) var(--sp-3)
    flex: 1

  .card-head
    display: flex
    align-items: flex-start
    justify-content: space-between
    gap: 4px

  .card-title
    margin: 0
    font-size: var(--fs-sm)
    font-weight: 600
    line-height: 1.3
    color: var(--c-on-surface)
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap
    min-width: 0

  .card-icon-actions
    display: inline-flex
    gap: 2px
    flex-shrink: 0

  .card-meta
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    font-size: var(--fs-xs)
    color: var(--c-muted)

  .meta-pill
    padding: 1px 7px
    border-radius: var(--radius-full)
    border: 1px solid var(--c-border-subtle)
    background: var(--c-surface)
    font-size: var(--fs-xs)
    color: var(--c-muted)

  .card-tags
    display: flex
    flex-wrap: wrap
    gap: 4px

  .mini-tag
    font-size: var(--fs-xs)
    color: var(--c-accent-ink)

  .card-note
    margin: 0
    font-size: var(--fs-xs)
    color: var(--c-muted)
    line-height: 1.4
    display: -webkit-box
    -webkit-line-clamp: 2
    -webkit-box-orient: vertical
    overflow: hidden

  .card-warn
    margin: 0
    display: flex
    align-items: center
    gap: 4px
    padding: 3px 6px
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-xs)

  .card-apply
    margin-top: auto
    padding-top: 4px

  .apply-btn
    width: 100%
    justify-content: center

  .inline-edit
    display: flex
    flex-direction: column
    gap: 6px
    padding-top: 6px
    border-top: 1px solid var(--c-border-subtle)

    &.compact
      margin-top: 6px

    label
      display: flex
      flex-direction: column
      gap: 2px
      font-size: var(--fs-xs)
      color: var(--c-muted)

    input, select
      min-height: 30px
      padding: 4px 6px
      background: var(--c-input)
      color: var(--c-on-surface)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      font-size: var(--fs-xs)

  .inline-edit-actions
    display: flex
    justify-content: flex-end
    gap: 6px
    padding-top: 4px

  .refmod-list
    list-style: none
    margin: 0
    padding: 0
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .refmod-row
    display: flex
    align-items: flex-start
    gap: var(--sp-3)
    padding: var(--sp-2) var(--sp-3)
    background: var(--c-surface-raised)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)

  .refmod-thumb
    width: 48px
    height: 48px
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    border: 1px solid var(--c-border-subtle)
    display: flex
    align-items: center
    justify-content: center
    overflow: hidden
    flex-shrink: 0
    color: var(--c-muted)

    img
      width: 100%
      height: 100%
      object-fit: cover

  .refmod-main
    flex: 1
    min-width: 0
    display: flex
    flex-direction: column
    gap: 4px

  .refmod-head
    display: flex
    align-items: center
    flex-wrap: wrap
    gap: 6px

  .refmod-name
    font-size: var(--fs-sm)
    font-weight: 600
    color: var(--c-on-surface)

  .refmod-actions
    display: inline-flex
    align-items: center
    gap: 4px
    flex-shrink: 0

    .applied
      background: var(--c-accent-subtle)
      border-color: var(--c-accent)
      color: var(--c-accent-ink)

  .num
    font-variant-numeric: tabular-nums

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    padding: 0
    margin: -1px
    overflow: hidden
    clip: rect(0, 0, 0, 0)
    white-space: nowrap
    border: 0
</style>
