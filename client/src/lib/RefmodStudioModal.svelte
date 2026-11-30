<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    Refused,
    createRefmod,
    decodeRefmod,
    importAssetUrl,
    rebakeRefmod,
    translateRefmodDescription,
    updateRefmod,
    type Label,
    type RefmodChangeResult,
    type RefmodItem,
  } from "./api";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import Picker from "./Picker.svelte";
  import {
    MAX_REFMOD_PICTURES,
    addRefmodPictures,
    formatRefmodUpdated,
    hasJapaneseText,
    moveRefmodPicture,
    removeRefmodPicture,
    replaceRefmodPicture,
    suggestRefmodCopyName,
    type RefmodPicture,
  } from "./refmod";
  import { imageUrls, images, type Pick } from "./view";

  let {
    item,
    allNames,
    labels = [],
    currentLabel = "",
    onapplied,
    onexpand,
    onclose,
  }: {
    item: RefmodItem;
    allNames: readonly string[];
    labels?: Label[];
    currentLabel?: string;
    onapplied: (
      result: RefmodChangeResult,
      mode: "save" | "rebake" | "copy" | "decode",
    ) => void;
    onexpand?: (name: string) => void;
    onclose: () => void;
  } = $props();

  let seq = 0;
  function initialPictures(source: RefmodItem): RefmodPicture[] {
    return source.assets.map((asset) => ({
      key: `asset:${asset.id}`,
      kind: "asset",
      id: asset.id,
      name: asset.name,
      url: asset.url,
      thumb: asset.thumb,
    }));
  }

  let pictures = $state<RefmodPicture[]>([]);
  let resolution = $state<1024 | 2048>(1024);
  let description = $state("");
  let jpMemo = $state("");
  let copyName = $state("");
  let loadedFor = $state("");
  let busy = $state<
    null | "save" | "rebake" | "copy" | "translate" | "decode" | "url"
  >(null);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let urlBarOpen = $state(false);
  let urlInput = $state("");
  let dragOver = $state(false);
  let dragFrom = $state<number | null>(null);
  let dragTarget = $state<number | null>(null);
  let pickerMode = $state<null | "add" | { replace: number }>(null);
  let fileInput = $state<HTMLInputElement | null>(null);
  let replaceFileIndex = $state<number | null>(null);

  const objectUrls = new Set<string>();

  function syncFromItem(source: RefmodItem) {
    releaseObjectUrls();
    pictures = initialPictures(source);
    resolution = source.resolution === 2048 ? 2048 : 1024;
    description = source.description;
    copyName = suggestRefmodCopyName(source.name, allNames);
  }

  $effect(() => {
    if (loadedFor !== item.name) {
      loadedFor = item.name;
      syncFromItem(item);
      jpMemo = "";
      error = null;
      notice = null;
    }
  });

  function releaseObjectUrls() {
    for (const url of objectUrls) {
      URL.revokeObjectURL(url);
    }
    objectUrls.clear();
  }

  onDestroy(releaseObjectUrls);

  function fileToPicture(file: File): RefmodPicture {
    seq += 1;
    const preview =
      typeof URL.createObjectURL === "function"
        ? URL.createObjectURL(file)
        : "";
    if (preview) {
      objectUrls.add(preview);
    }
    return {
      key: `file:${seq}:${file.name}`,
      kind: "file",
      file,
      name: file.name,
      preview,
    };
  }

  function pickToPicture(pick: Pick): RefmodPicture | null {
    if (pick.kind === "asset") {
      return {
        key: `asset:${pick.id}`,
        kind: "asset",
        id: pick.id,
        name: pick.name ?? pick.id,
        url: `/api/assets/${pick.id}`,
        thumb: `/api/assets/${pick.id}/thumb`,
      };
    }
    if (pick.kind === "file") {
      return fileToPicture(pick.file);
    }
    return null;
  }

  function appendPictures(incoming: RefmodPicture[]) {
    const added = addRefmodPictures(pictures, incoming, MAX_REFMOD_PICTURES);
    pictures = added.pictures;
    if (added.dropped > 0) {
      error = `元画像は最大 ${MAX_REFMOD_PICTURES} 枚までです（${added.dropped} 枚を省きました）`;
    } else {
      error = null;
    }
  }

  function applyFiles(files: File[], replaceAt: number | null = null) {
    if (files.length === 0) {
      return;
    }
    if (replaceAt !== null) {
      pictures = replaceRefmodPicture(
        pictures,
        replaceAt,
        fileToPicture(files[0]),
      );
      error = null;
      return;
    }
    appendPictures(files.map(fileToPicture));
  }

  async function importUrls(urls: string[], replaceAt: number | null = null) {
    const targets = replaceAt !== null ? urls.slice(0, 1) : urls;
    if (targets.length === 0 || busy) {
      return;
    }
    busy = "url";
    error = null;
    try {
      const imported: RefmodPicture[] = [];
      for (const raw of targets) {
        const asset = await importAssetUrl(raw, currentLabel || undefined);
        imported.push({
          key: `asset:${asset.id}`,
          kind: "asset",
          id: asset.id,
          name: asset.name,
          url: `/api/assets/${asset.id}`,
          thumb: `/api/assets/${asset.id}/thumb`,
        });
      }
      if (replaceAt !== null && imported[0]) {
        pictures = replaceRefmodPicture(pictures, replaceAt, imported[0]);
      } else {
        appendPictures(imported);
      }
      urlInput = "";
      urlBarOpen = false;
    } catch (err) {
      error =
        err instanceof Refused
          ? err.message
          : "URL から画像を取り込めませんでした";
    } finally {
      busy = null;
    }
  }

  function onDropZone(event: DragEvent) {
    event.preventDefault();
    dragOver = false;
    if (dragFrom !== null) {
      return;
    }
    const files = images(event.dataTransfer, true);
    if (files.length > 0) {
      applyFiles(files);
      return;
    }
    const urls = imageUrls(event.dataTransfer, true);
    if (urls.length > 0) {
      void importUrls(urls);
    }
  }

  function onPasteStudio(event: ClipboardEvent) {
    const target = event.target as HTMLElement | null;
    if (
      target &&
      (target.tagName === "INPUT" || target.tagName === "TEXTAREA")
    ) {
      return;
    }
    const files = images(event.clipboardData, true);
    if (files.length > 0) {
      event.preventDefault();
      applyFiles(files);
      return;
    }
    const urls = imageUrls(event.clipboardData, true);
    if (urls.length > 0) {
      event.preventDefault();
      void importUrls(urls);
    }
  }

  function onTileDragStart(index: number, event: DragEvent) {
    dragFrom = index;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", String(index));
    }
  }

  function onTileDragOver(index: number, event: DragEvent) {
    if (dragFrom === null) {
      return;
    }
    event.preventDefault();
    dragTarget = index;
  }

  function onTileDrop(index: number, event: DragEvent) {
    if (dragFrom === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    pictures = moveRefmodPicture(pictures, dragFrom, index);
    dragFrom = null;
    dragTarget = null;
  }

  function onTileDragEnd() {
    dragFrom = null;
    dragTarget = null;
  }

  function openFileDialog(replaceAt: number | null) {
    replaceFileIndex = replaceAt;
    if (!fileInput) {
      return;
    }
    fileInput.multiple = replaceAt === null;
    fileInput.value = "";
    fileInput.click();
  }

  function onFileInputChange() {
    const picked = Array.from(fileInput?.files ?? []);
    const at = replaceFileIndex;
    replaceFileIndex = null;
    applyFiles(picked, at);
  }

  function onPickerChosen(picks: Pick[]) {
    const mode = pickerMode;
    pickerMode = null;
    const converted = picks
      .map(pickToPicture)
      .filter((pic): pic is RefmodPicture => pic !== null);
    if (mode && typeof mode === "object" && converted[0]) {
      pictures = replaceRefmodPicture(pictures, mode.replace, converted[0]);
      error = null;
    } else if (converted.length > 0) {
      appendPictures(converted);
    }
  }

  function onPickerFiles(picks: Pick[]) {
    const mode = pickerMode;
    if (picks.length > 0) {
      onPickerChosen(picks);
    } else {
      pickerMode = null;
    }
    openFileDialog(mode && typeof mode === "object" ? mode.replace : null);
  }

  function onPickerPaste(picks: Pick[], files: File[]) {
    const mode = pickerMode;
    pickerMode = null;
    const fromPicks = picks
      .map(pickToPicture)
      .filter((pic): pic is RefmodPicture => pic !== null);
    const fromFiles = files.map(fileToPicture);
    const combined = [...fromPicks, ...fromFiles];
    if (mode && typeof mode === "object" && combined[0]) {
      pictures = replaceRefmodPicture(pictures, mode.replace, combined[0]);
    } else if (combined.length > 0) {
      appendPictures(combined);
    }
  }

  function refArgs(): (File | string)[] {
    return pictures.map((pic) =>
      pic.kind === "asset" ? `asset:${pic.id}` : pic.file,
    );
  }

  function errorMessage(err: unknown, fallback: string): string {
    if (err instanceof Refused) {
      if (err.error === "refmod_exists") {
        return "同じ名前の RefMod が既にあります";
      }
      if (err.error === "refmod_not_allowed") {
        return "このフォルダの RefMod は上書きできません（別名コピーで再生成してください）";
      }
      if (err.error === "refmod_not_managed") {
        return "この RefMod は上書きできません（別名コピーで再生成してください）";
      }
      if (err.error === "invalid_refmod") {
        return "RefMod 名は半角英数字・_・- の 1〜64 文字で入力してください";
      }
      if (err.error === "refmod_empty") {
        return "元画像を 1 枚以上入れてください";
      }
      return err.message || fallback;
    }
    return fallback;
  }

  async function saveDescriptionOnly(event: SubmitEvent) {
    event.preventDefault();
    if (busy) {
      return;
    }
    busy = "save";
    error = null;
    notice = null;
    try {
      const updated = await updateRefmod(item.name, { description });
      onapplied(updated, "save");
      onclose();
    } catch (err) {
      error = errorMessage(err, "外見要約を保存できませんでした");
    } finally {
      busy = null;
    }
  }

  async function translateMemo() {
    if (busy) {
      return;
    }
    const source =
      jpMemo.trim() || (hasJapaneseText(description) ? description.trim() : "");
    if (!source) {
      error = "翻訳する日本語メモを入力してください";
      return;
    }
    busy = "translate";
    error = null;
    notice = null;
    try {
      const res = await translateRefmodDescription(source, item.name);
      description = res.description;
      notice = "英語の外見要約へ反映しました（手編集できます）";
    } catch (err) {
      error = errorMessage(err, "ローカル LLM での翻訳に失敗しました");
    } finally {
      busy = null;
    }
  }

  async function decodeFromLatents() {
    if (busy || !item.can_decode) {
      return;
    }
    busy = "decode";
    error = null;
    notice = null;
    try {
      const res = await decodeRefmod(item.name);
      const refreshed = res.items?.find((entry) => entry.name === res.name);
      if (refreshed) {
        releaseObjectUrls();
        pictures = initialPictures(refreshed);
        if (!description.trim() && refreshed.description) {
          description = refreshed.description;
        }
      }
      onapplied(res, "decode");
      notice = `VAE から ${refreshed?.assets.length ?? pictures.length} 枚を復元しました`;
    } catch (err) {
      error = errorMessage(err, "VAE からの復元に失敗しました");
    } finally {
      busy = null;
    }
  }

  async function handleOverwriteRebake() {
    if (busy || !item.can_overwrite || pictures.length === 0) {
      return;
    }
    busy = "rebake";
    error = null;
    notice = null;
    try {
      const res = await rebakeRefmod(
        item.name,
        refArgs(),
        resolution,
        description,
        { autoDescribe: false },
      );
      const refreshed = res.items?.find((entry) => entry.name === res.name);
      if (refreshed) {
        releaseObjectUrls();
        pictures = initialPictures(refreshed);
        description = refreshed.description;
        resolution = refreshed.resolution === 2048 ? 2048 : 1024;
      }
      onapplied(res, "rebake");
      notice = refreshed
        ? `「${refreshed.name}」を上書き再生成しました（${refreshed.tokens.toLocaleString()} tok）`
        : "上書き再生成しました";
    } catch (err) {
      error = errorMessage(err, "RefMod の上書き再生成に失敗しました");
    } finally {
      busy = null;
    }
  }

  async function handleCopyRebake() {
    const trimmed = copyName.trim();
    if (busy || pictures.length === 0 || !trimmed) {
      if (!trimmed) {
        error = "別名コピーの RefMod 名を入力してください";
      }
      return;
    }
    busy = "copy";
    error = null;
    notice = null;
    try {
      const res = await createRefmod(
        trimmed,
        refArgs(),
        resolution,
        description,
        { autoDescribe: false, createOnly: true },
      );
      onapplied(res, "copy");
      copyName = suggestRefmodCopyName(
        res.name,
        res.refmods.includes(res.name)
          ? res.refmods
          : [...res.refmods, res.name],
      );
      const created = res.items?.find((entry) => entry.name === res.name);
      notice = created
        ? `「${created.name}」として別名作成しました（${created.tokens.toLocaleString()} tok）`
        : `「${res.name}」として別名作成しました`;
    } catch (err) {
      error = errorMessage(err, "別名コピーの再生成に失敗しました");
    } finally {
      busy = null;
    }
  }

  function close() {
    if (!busy) {
      onclose();
    }
  }

  const updatedLabel = $derived(formatRefmodUpdated(item.updated_unix));
  const overwriteDisabledReason = $derived(
    !item.can_overwrite
      ? "組込みサンプルまたは別フォルダの RefMod は上書きできません（別名コピーを使用）"
      : pictures.length === 0
        ? "元画像を 1 枚以上入れてください"
        : undefined,
  );
</script>

<Modal title={`RefMod「${item.name}」`} wide onclose={close}>
  <form
    class="studio-form"
    onsubmit={saveDescriptionOnly}
    onpaste={onPasteStudio}
  >
    <div class="studio-meta">
      <span class="badge">
        {item.dir ? `フォルダ: ${item.dir}` : "フォルダ: ルート"}
      </span>
      {#if item.members > 0}
        <span class="badge">{item.members} 枚</span>
      {/if}
      {#if item.tokens > 0}
        <span class="badge">{item.tokens.toLocaleString()} tok</span>
      {/if}
      {#if item.resolution > 0}
        <span class="badge">{item.resolution}px</span>
      {/if}
      {#if updatedLabel}
        <span class="badge">更新 {updatedLabel}</span>
      {/if}
      {#if !item.can_manage}
        <span class="badge">組込みサンプル</span>
      {/if}
    </div>

    <section
      class="studio-sources"
      class:over={dragOver}
      aria-label="元画像一覧"
      ondragover={(event) => {
        if (dragFrom === null) {
          event.preventDefault();
          dragOver = true;
        }
      }}
      ondragleave={() => (dragOver = false)}
      ondrop={onDropZone}
    >
      <div class="studio-head">
        <span class="studio-label">
          元画像（{pictures.length}/{MAX_REFMOD_PICTURES}）
        </span>
        <div class="studio-tools">
          <button
            class="btn small"
            type="button"
            disabled={busy !== null || pictures.length >= MAX_REFMOD_PICTURES}
            onclick={() => (pickerMode = "add")}
          >
            <Icon name="image" />
            <span>ライブラリ</span>
          </button>
          <button
            class="btn small"
            type="button"
            disabled={busy !== null || pictures.length >= MAX_REFMOD_PICTURES}
            onclick={() => openFileDialog(null)}
          >
            <Icon name="plus" />
            <span>ファイル</span>
          </button>
          <button
            class="btn small"
            type="button"
            disabled={busy !== null || pictures.length >= MAX_REFMOD_PICTURES}
            onclick={() => (urlBarOpen = !urlBarOpen)}
          >
            <span>URL</span>
          </button>
          {#if item.can_decode}
            <button
              class="btn small"
              type="button"
              disabled={busy !== null}
              title=".safetensors 内の潜在テンソルを VAE デコードして元画像として取り込む"
              onclick={() => void decodeFromLatents()}
            >
              {busy === "decode" ? "復元中…" : "VAE 復元"}
            </button>
          {/if}
          {#if onexpand && item.assets.length > 0}
            <button
              class="btn small"
              type="button"
              disabled={busy !== null}
              onclick={() => onexpand?.(item.name)}
            >
              設定画に展開
            </button>
          {/if}
        </div>
      </div>

      {#if urlBarOpen}
        <div class="inline-row">
          <input
            type="url"
            bind:value={urlInput}
            placeholder="https://... 画像 URL を貼り付け"
            aria-label="取り込む画像 URL"
            disabled={busy !== null}
            onkeydown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                if (urlInput.trim()) {
                  void importUrls([urlInput.trim()]);
                }
              }
            }}
          />
          <button
            class="btn small"
            type="button"
            disabled={busy !== null || !urlInput.trim()}
            onclick={() => void importUrls([urlInput.trim()])}
          >
            {busy === "url" ? "取込中…" : "取込"}
          </button>
        </div>
      {/if}

      {#if pictures.length > 0}
        <div class="studio-grid">
          {#each pictures as pic, index (pic.key)}
            <div
              class="studio-tile"
              class:dragging={dragFrom === index}
              class:drop-target={dragTarget === index && dragFrom !== index}
              draggable={busy === null}
              role="listitem"
              ondragstart={(event) => onTileDragStart(index, event)}
              ondragover={(event) => onTileDragOver(index, event)}
              ondrop={(event) => onTileDrop(index, event)}
              ondragend={onTileDragEnd}
            >
              <div class="tile-media">
                {#if pic.kind === "asset"}
                  <a
                    href={pic.url}
                    target="_blank"
                    rel="noreferrer"
                    title={pic.name}
                  >
                    <img src={pic.thumb} alt={pic.name} loading="lazy" />
                  </a>
                {:else}
                  <img src={pic.preview} alt={pic.name} />
                {/if}
                <span class="tile-order">#{index + 1}</span>
              </div>
              <div class="tile-bar">
                <button
                  class="icon-btn tile-btn"
                  type="button"
                  aria-label={`${index + 1} 番目を前へ移動`}
                  title="前へ移動"
                  disabled={busy !== null || index === 0}
                  onclick={() =>
                    (pictures = moveRefmodPicture(pictures, index, index - 1))}
                >
                  <Icon name="chevron-left" />
                </button>
                <button
                  class="icon-btn tile-btn"
                  type="button"
                  aria-label={`${index + 1} 番目を次へ移動`}
                  title="次へ移動"
                  disabled={busy !== null || index === pictures.length - 1}
                  onclick={() =>
                    (pictures = moveRefmodPicture(pictures, index, index + 1))}
                >
                  <Icon name="chevron-right" />
                </button>
                <button
                  class="icon-btn tile-btn"
                  type="button"
                  aria-label={`${index + 1} 番目を差し替える`}
                  title="画像を差し替える"
                  disabled={busy !== null}
                  onclick={() => (pickerMode = { replace: index })}
                >
                  <Icon name="refresh-cw" />
                </button>
                <button
                  class="icon-btn tile-btn danger-btn"
                  type="button"
                  aria-label={`${index + 1} 番目を削除`}
                  title="削除"
                  disabled={busy !== null}
                  onclick={() =>
                    (pictures = removeRefmodPicture(pictures, index))}
                >
                  <Icon name="x" />
                </button>
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="studio-empty">
          <p>
            画像をドロップ・貼付、または上から追加できます（外部作成 RefMod は
            VAE 復元にも対応）。
          </p>
        </div>
      {/if}

      <input
        bind:this={fileInput}
        class="sr-only"
        type="file"
        accept="image/*"
        onchange={onFileInputChange}
      />
    </section>

    <div class="studio-res" role="radiogroup" aria-label="再ベイク解像度">
      <span class="studio-label">再ベイク解像度</span>
      <div class="studio-res-pills">
        {#each [1024, 2048] as res (res)}
          <label>
            <input
              type="radio"
              name="studio-refmod-res"
              value={res}
              checked={resolution === res}
              disabled={busy !== null}
              onchange={() => (resolution = res as 1024 | 2048)}
            />
            <span>{res}px</span>
          </label>
        {/each}
      </div>
    </div>

    <div class="studio-desc">
      <label class="studio-field">
        <span>外見要約（英語・直接編集可）</span>
        <textarea
          rows="2"
          bind:value={description}
          placeholder="2D cel-shaded anime girl with silver bob hair, blue eyes, and dark jacket."
          disabled={busy !== null}></textarea>
      </label>
      <div class="inline-row">
        <input
          type="text"
          bind:value={jpMemo}
          placeholder="日本語メモから英語へ翻訳（例: 銀髪ショート・青い目・黒ジャケット）"
          aria-label="日本語メモ"
          disabled={busy !== null}
          onkeydown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              void translateMemo();
            }
          }}
        />
        <button
          class="btn small"
          type="button"
          disabled={busy !== null}
          onclick={() => void translateMemo()}
        >
          <Icon name="sparkles" />
          <span>{busy === "translate" ? "翻訳中…" : "英語へ翻訳"}</span>
        </button>
      </div>
    </div>

    <div class="copy-row">
      <label class="copy-field">
        <span>別名コピー名</span>
        <input
          type="text"
          bind:value={copyName}
          placeholder="例: name_v2"
          maxlength="64"
          pattern="[A-Za-z0-9_-]+"
          disabled={busy !== null}
        />
      </label>
      <button
        class="btn small"
        type="button"
        disabled={busy !== null || pictures.length === 0 || !copyName.trim()}
        title={pictures.length === 0
          ? "元画像を 1 枚以上入れてください"
          : "別名コピーとして新しい RefMod を生成する"}
        onclick={() => void handleCopyRebake()}
      >
        {busy === "copy" ? "作成中…" : "別名コピーして再生成"}
      </button>
    </div>

    {#if notice}
      <p class="studio-notice" role="status">{notice}</p>
    {/if}
    {#if error}
      <p class="problem" role="alert">{error}</p>
    {/if}

    <div class="actions">
      <button
        class="btn"
        type="button"
        disabled={busy !== null}
        onclick={close}
      >
        閉じる
      </button>
      <button class="btn" type="submit" disabled={busy !== null}>
        {busy === "save" ? "保存中…" : "要約を保存"}
      </button>
      <button
        class="btn primary"
        type="button"
        disabled={busy !== null || !item.can_overwrite || pictures.length === 0}
        title={overwriteDisabledReason}
        onclick={() => void handleOverwriteRebake()}
      >
        {busy === "rebake" ? "再生成中…" : "上書き再生成"}
      </button>
    </div>
  </form>
</Modal>

{#if pickerMode}
  <Picker
    title={typeof pickerMode === "object"
      ? `元画像 #${pickerMode.replace + 1} を差し替える`
      : "RefMod の元画像を追加"}
    room={typeof pickerMode === "object"
      ? 1
      : Math.max(1, MAX_REFMOD_PICTURES - pictures.length)}
    stocks={labels.length > 0}
    {labels}
    current={currentLabel}
    onfiles={onPickerFiles}
    onpaste={onPickerPaste}
    onpick={onPickerChosen}
    onclose={() => (pickerMode = null)}
  />
{/if}

<style lang="sass">
  .studio-form
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .studio-meta
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)
    font-variant-numeric: tabular-nums

  .badge
    padding: 2px var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .studio-sources
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)

    &.over
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

  .studio-head
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .studio-label
    font-size: var(--fs-sm)
    font-weight: 500
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

  .studio-tools
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)

  .btn.small
    display: inline-flex
    align-items: center
    gap: 4px
    padding: 4px 10px
    font-size: var(--fs-xs)

  .inline-row
    display: flex
    align-items: center
    gap: var(--sp-2)

    input
      flex: 1 1 0
      min-width: 0
      padding: 6px var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-sm)

  .studio-sources .inline-row input
    background: var(--c-surface-raised)

  .studio-grid
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(92px, 1fr))
    gap: var(--sp-2)
    max-height: 220px
    overflow-y: auto

  .studio-tile
    display: flex
    flex-direction: column
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    overflow: hidden
    cursor: grab

    &.dragging
      opacity: 0.45

    &.drop-target
      border: 2px solid var(--c-accent)
      background: var(--c-accent-subtle)

  .tile-media
    position: relative
    aspect-ratio: 1 / 1
    background: var(--c-surface)
    overflow: hidden

    a, img
      display: block
      width: 100%
      height: 100%

    img
      object-fit: contain

  .tile-order
    position: absolute
    left: 0
    bottom: 0
    padding: 0 6px
    border-top-right-radius: var(--radius-sm)
    background: var(--c-scrim)
    color: #fff
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    line-height: 18px

  .tile-bar
    display: grid
    grid-template-columns: repeat(4, 1fr)
    border-top: 1px solid var(--c-border)
    background: var(--c-surface-raised)

  .tile-btn
    width: 100%
    height: 26px
    border: none
    border-radius: 0
    background: transparent
    color: var(--c-on-surface)
    display: inline-flex
    align-items: center
    justify-content: center
    padding: 0
    cursor: pointer

    &:hover:not(:disabled)
      background: var(--c-hover-1)

    &:disabled
      opacity: 0.35
      cursor: default

    &.danger-btn:hover:not(:disabled)
      color: var(--c-danger)
      background: var(--c-danger-subtle)

  .studio-empty
    padding: var(--sp-3)
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-sm)
    text-align: center

    p
      margin: 0
      color: var(--c-muted)
      font-size: var(--fs-sm)

  .studio-res
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .studio-res-pills
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

    label
      display: inline-flex
      align-items: center
      gap: 6px
      padding: 3px 10px
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      background: var(--c-surface)
      font-size: var(--fs-sm)
      font-variant-numeric: tabular-nums
      cursor: pointer

      &:has(input:checked)
        border-color: var(--c-accent)
        background: var(--c-accent-subtle)

  .studio-desc
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .studio-field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

    span
      font-size: var(--fs-sm)
      color: var(--c-muted)

    textarea
      width: 100%
      padding: 6px var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-sm)
      line-height: 1.45
      resize: vertical

  .copy-row
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    padding-top: var(--sp-2)
    border-top: 1px solid var(--c-border)

  .copy-field
    display: flex
    align-items: center
    gap: var(--sp-2)
    flex: 1 1 240px
    min-width: 0

    span
      flex-shrink: 0
      font-size: var(--fs-sm)
      color: var(--c-muted)

    input
      flex: 1 1 0
      min-width: 0
      padding: 6px var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-sm)

  .studio-notice
    margin: 0
    padding: var(--sp-2)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    color: var(--c-on-surface)
    font-size: var(--fs-sm)

  .problem
    margin: 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
    flex-wrap: wrap
    gap: var(--sp-2)

  .btn.primary
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-surface)
    font-weight: 600

    &:hover:not(:disabled)
      background: var(--c-accent)
      filter: brightness(1.1)

  .sr-only
    position: absolute
    width: 1px
    height: 1px
    padding: 0
    margin: -1px
    overflow: hidden
    clip: rect(0, 0, 0, 0)
    border: 0
</style>
